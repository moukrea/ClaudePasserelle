// Runtime coaching: pure rules over one tool call and its result. A long
// prompt fades over a session; a precise answer at the moment of the mistake
// does not. Mechanical slips are fixed with a one-line note; behavioural ones
// are refused with the right way to do it, so the model learns for the rest of
// the session.

const TAG = 'passerelle'

// Read prints `cat -n` lines: right-aligned number, then a tab (some models
// copy the arrow form `12→`).
const LINE_PREFIX = /^[ \t]*\d+(?:\t|→)/

/** old_string (and new_string) copied with Read's line-number prefixes, or null. */
export const stripLinePrefixes = (
  oldString: string,
  newString: string,
): { old_string: string; new_string: string } | null => {
  const hasPrefixes = (text: string) => {
    const lines = text.split('\n').filter((l) => l.trim() !== '')
    return lines.length > 0 && lines.every((l) => LINE_PREFIX.test(l))
  }
  if (!hasPrefixes(oldString)) return null
  const strip = (text: string) =>
    text
      .split('\n')
      .map((l) => l.replace(LINE_PREFIX, ''))
      .join('\n')
  return {
    old_string: strip(oldString),
    new_string: hasPrefixes(newString) ? strip(newString) : newString,
  }
}

export const NOTE_PREFIXES = `${TAG}: removed the Read line-number prefixes from old_string before applying this edit. Never copy them: they are not part of the file.`

export const NOTE_AMPERSAND = `${TAG}: ran this with run_in_background: true instead of a trailing \`&\`, so that you are notified when it ends. Use run_in_background yourself next time; a shell \`&\` job is not tracked and ps may not list it.`

/** The command without its trailing shell `&`, when it ends with one (not `&&`). */
export const backgroundFix = (command: string): string | null => {
  const body = /^([\s\S]*[^&\s])\s*(?<!&)&\s*$/.exec(command)?.[1]
  if (body === undefined || /^\s*(?:nohup\s+)?$/.test(body)) return null
  return body.replace(/^\s*nohup\s+/, '').trim()
}

export const NOTE_NOTIFIED = `${TAG}: a background command you started has ended. Read its result if the task needs it, then finish the task. Your reply is what the user reads: give them what they asked for (the value, the outcome) in so many words, not just "done".`

/** A background command this mod saw start and has not seen end. */
export type Running = {
  id: string
  key: string
  command: string
  at: number
  /** The file its output goes to, when the start result named it. */
  output?: string
  /** Calls so far that read that output. */
  polls: number
  /** How often each other command was sent while it runs, to spot checking in a loop. */
  checks?: Record<string, number>
}

/** Reads of a running job's output allowed before the mod says to stop polling. */
export const MAX_POLLS = 2

/**
 * What a shell command runs, so two spellings of one job compare equal:
 * `./job.sh`, `bash job.sh` and `nohup /abs/job.sh > log 2>&1 &` all give
 * `job.sh`; `npm run build` gives `npm run build`. Null for an empty command.
 */
export const jobKey = (command: string): string | null => {
  let text = command.trim().replace(/^(?:cd\s+[^;&|]+(?:&&|;)\s*)+/, '')
  text = text.split(/\s*(?:[0-9]?>{1,2}|\||&&|;|&\s*$|&\s)/)[0] ?? ''
  const words = text.split(/\s+/).filter(Boolean)
  while (words.length > 0) {
    const w = words[0]!
    if (/^[A-Za-z_][A-Za-z0-9_]*=/.test(w) || w === 'nohup' || w === 'exec' || w === 'env') words.shift()
    else if (w === 'timeout' && words.length > 1) words.splice(0, 2)
    else if (/^(?:ba|z)?sh$/.test(w) && words.length > 1) words.shift()
    else break
  }
  if (words.length === 0) return null
  words[0] = words[0]!.replace(/^.*\//, '')
  return words.join(' ')
}

const ago = (now: number, at: number) => {
  const s = Math.max(0, Math.round((now - at) / 1000))
  return s < 120 ? `${s} s` : `${Math.round(s / 60)} min`
}

const WAIT_FOR_IT =
  "Its completion notification arrives by itself and wakes you: meanwhile do other work, or end your turn with a one-line status if nothing else is left. Don't poll it or start it again (ps may not list it)."

/** A foreground `sleep N`, alone or before other commands; null when allowed. */
export const sleepDenial = (
  command: string,
  isBackground: boolean,
  running: readonly Running[] = [],
  now = 0,
): string | null => {
  if (isBackground) return null
  const m = /^\s*sleep\s+(\d+(?:\.\d+)?)[smh]?\s*(?:(?:&&|;)\s*([\s\S]*))?$/.exec(command)
  if (!m) return null
  const job = running[running.length - 1]
  if (job)
    return `${TAG}: foreground sleep is blocked here. \`${job.command.slice(0, 200)}\` is still running in the background (task ${job.id}, started ${ago(now, job.at)} ago). ${WAIT_FOR_IT}`
  const rest = m[2]?.trim()
  const instead = rest
    ? `To check something later, run \`${rest}\` now, or start the long-running part with run_in_background: true and keep working.`
    : 'To wait for a command, start it with run_in_background: true and keep working.'
  return `${TAG}: foreground sleep is blocked here. ${instead} You are notified when a background command ends. To wait for a condition, use Monitor with an until-loop if Monitor is listed.`
}

/** Starting again a command that still runs in the background; null otherwise. */
export const relaunchDenial = (command: string, running: readonly Running[], now: number): string | null => {
  const key = jobKey(command)
  const job = key ? running.find((r) => r.key === key) : undefined
  if (!job) return null
  return `${TAG}: \`${job.command.slice(0, 200)}\` is already running in the background (task ${job.id}, started ${ago(now, job.at)} ago); starting it again would run it twice. ${WAIT_FOR_IT} To read its output so far, Read its output file.`
}

const FOLLOW = /(?:^|[;&|(]\s*)(?:tail\s+(?:-\w*[fF]\w*|--follow)\b|watch\s|less\s+\+F\b|journalctl\s+(?:.*\s)?-f\b)/

/** A command that follows output and never ends on its own, such as `tail -f`. */
export const followDenial = (command: string, isBackground: boolean): string | null => {
  if (isBackground || !FOLLOW.test(command)) return null
  return `${TAG}: \`${command.slice(0, 120)}\` never ends by itself: it would block until the timeout, then go on running in the background. To read output so far, read it once (cat, tail -n, Read). To wait for a background command, do other work or end your turn: its notification wakes you.`
}

const NEEDS_USER =
  /\b\w*(?:API_?KEY|TOKEN|SECRET|PASSWORD|CREDENTIALS?)\b[^\n]{0,40}?\b(?:is not set|not set|missing|required|is empty)\b|\b(?:401 Unauthorized|403 Forbidden|invalid api key|could not resolve host|name or service not known|network is unreachable)\b/i

/** Added to output that shows a failure only the user can fix (a credential, network access). */
export const needsUserNote = (output: string): string | null => {
  const hit = NEEDS_USER.exec(output)
  if (!hit) return null
  return `${TAG}: "${hit[0].slice(0, 80)}" needs something only the user has. Leave that failure as it is: don't mock, skip or change code to make it pass. Fix the rest, then tell the user what they need to provide.`
}

/** The output file a background start result names, if any. */
export const outputPathOf = (text: string): string | undefined =>
  /Output is being written to:\s*(\S+?)[.,]?(?:\s|$)/.exec(text)?.[1]

/** The running job whose output this call reads, if any. */
export const polledJob = (input: string, running: readonly Running[]): Running | undefined =>
  running.find((r) => input.includes(`${r.id}.output`) || (r.output !== undefined && input.includes(r.output)))

/** Sending the same command a third time while a job runs, such as `ls out/`. */
export const checkDenial = (command: string, job: Running, now: number): string =>
  `${TAG}: you have already run \`${command.slice(0, 120)}\` twice while \`${job.command.slice(0, 120)}\` runs (task ${job.id}, started ${ago(now, job.at)} ago); what it checks will not change before the job ends. ${WAIT_FOR_IT}`

/** Reading a running job's output once too often. */
export const pollDenial = (job: Running, now: number): string =>
  `${TAG}: \`${job.command.slice(0, 200)}\` is still running (task ${job.id}, started ${ago(now, job.at)} ago) and you have read its output ${job.polls - 1} times. Polling does not make it finish sooner. ${WAIT_FOR_IT}`

/** The task ids a task-notification reports as ended. */
export const endedTasks = (text: string): string[] =>
  [...text.matchAll(/<task-id>\s*([^<\s]+)\s*<\/task-id>/g)].map((m) => m[1]!)

/** The call's arguments as one stable string, without the engine's reserved keys. */
export const callKey = (input: Record<string, unknown>): string => {
  const RESERVED = new Set(['tool_use_id', 'agentId', 'requestMeta', 'consent'])
  const sorted = (value: unknown): unknown =>
    Array.isArray(value)
      ? value.map(sorted)
      : value && typeof value === 'object'
        ? Object.fromEntries(
            Object.keys(value as object)
              .sort()
              .map((k) => [k, sorted((value as Record<string, unknown>)[k])]),
          )
        : value
  const args = Object.fromEntries(Object.entries(input).filter(([k]) => !RESERVED.has(k)))
  return JSON.stringify(sorted(args))
}

export const repeatDenial = (tool: string, failures: number, lastError: string): string =>
  `${TAG}: this exact ${tool} call has already failed ${failures} times. Last error: ${lastError.slice(0, 400)}\nDo not send it again. Change the approach (different arguments, another tool, read more context) or ask the user.`

/** Context added to a failed result, by what the failure says; null when none fits. */
export const contextFor = (tool: string, failure: string, wasDenied: boolean): string | null => {
  const text = failure.toLowerCase()
  if (
    wasDenied ||
    /doesn't want to proceed|user (?:denied|rejected|declined)|permission (?:to use .* )?(?:was )?denied|blocked by (?:a )?hook|pretooluse/.test(
      text,
    )
  )
    return `${TAG}: this refusal is a decision by the user or their settings. Getting the same effect another way (a variant, another command, a script you write, another tool) is the same refusal: don't. Follow the reason given. Then look for the route the project provides: read its scripts, their --help and its docs for an option that does the job. If there is none, tell the user what you need.`
  if (tool === 'Edit' && /string to replace not found|old_string .*not found/.test(text))
    return `${TAG}: old_string must match the file exactly. Read the region again (offset and limit around the lines you want), copy the text exactly as it is now, without the line-number prefixes, then retry once.`
  if (/has not been read yet|read it first/.test(text))
    return `${TAG}: read the file with Read before changing it. To change part of an existing file, use Edit; Write is for new files or full rewrites.`
  if (/inputvalidationerror|no such tool|tool .* not found|unknown tool/.test(text))
    return `${TAG}: if this tool was listed as deferred, its schema is not loaded: call ToolSearch with "select:${tool}" first, then call it with exactly the parameters of its schema. Call only tools that are listed.`
  return null
}
