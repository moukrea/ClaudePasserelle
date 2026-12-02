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

/** A foreground `sleep N`, alone or before other commands; null when allowed. */
export const sleepDenial = (command: string, isBackground: boolean): string | null => {
  if (isBackground) return null
  const m = /^\s*sleep\s+(\d+(?:\.\d+)?)[smh]?\s*(?:(?:&&|;)\s*([\s\S]*))?$/.exec(command)
  if (!m) return null
  const rest = m[2]?.trim()
  const instead = rest
    ? `To check something later, run \`${rest}\` now, or start the long-running part with run_in_background: true and keep working.`
    : 'To wait for a command, start it with run_in_background: true and keep working.'
  return `${TAG}: foreground sleep is blocked here. ${instead} You are notified when a background command ends. To wait for a condition, use Monitor with an until-loop.`
}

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
    return `${TAG}: this refusal is a decision by the user or their settings. Do not retry this call or a variant of it. Follow the reason given, take another route, or ask the user.`
  if (tool === 'Edit' && /string to replace not found|old_string .*not found/.test(text))
    return `${TAG}: old_string must match the file exactly. Read the region again (offset and limit around the lines you want), copy the text exactly as it is now, without the line-number prefixes, then retry once.`
  if (/has not been read yet|read it first/.test(text))
    return `${TAG}: read the file with Read before changing it. To change part of an existing file, use Edit; Write is for new files or full rewrites.`
  if (/inputvalidationerror|no such tool|tool .* not found|unknown tool/.test(text))
    return `${TAG}: if this tool was listed as deferred, its schema is not loaded: call ToolSearch with "select:${tool}" first, then call it with exactly the parameters of its schema. Call only tools that are listed.`
  return null
}
