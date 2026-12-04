// The passerelle mod: gives third-party models routed by Claude Passerelle the Claude
// Code know-how that Claude models learn in training. It acts only on
// `passerelle/*` models whose upstream is not a Claude model; a Claude session
// is left byte-identical.
//
// 1. Prompt: Claude Code sends recent model ids its short prompt (`lean_body`,
//    about 7.5k characters), because current Claude models already know the
//    rest. For a third-party model the mod sends the full prompt the engine
//    still writes for older Claude models (about 28.7k), then a field manual.
// 2. Coaching: tool calls are checked against a few rules (coach.ts).
// 3. A status entry and /passerelle say when the mod is acting.

import type { EngineInterface, PromptComposeSection, Register } from 'claude-code'
import { isAnthropic, isPasserelle, lookup, type Model, tierOf, tierModel, servedLabel } from './catalog'
import {
  callKey,
  contextFor,
  endedTasks,
  jobKey,
  NOTE_PREFIXES,
  checkDenial,
  NOTE_NOTIFIED,
  NOTE_AMPERSAND,
  backgroundFix,
  needsUserNote,
  followDenial,
  outputPathOf,
  pollDenial,
  polledJob,
  MAX_POLLS,
  relaunchDenial,
  repeatDenial,
  type Running,
  sleepDenial,
  stripLinePrefixes,
} from './coach'
import { manual, MANUAL_ID, TOOL_NOTES } from './manual'
import { MARK, parseHeld, ask as askHeld, setDeclining, headers as confirmHeaders, isLocal } from './confirm'
import type { TurnStepChunk, TurnStepInput, TurnStepResult, StreamNext } from 'claude-code'

/** A model id the engine still writes its full prompt for. */
const FULL_FROM = 'claude-sonnet-4-5'
/** Lean sections the full prompt already covers in its own words. */
const LEAN_COVERED = new Set(['lean_body', 'action_caution'])
const MAIN = ''
const MAX_FAILURES = 2

type Composed = { model: string; label: string; leanChars: number; sentChars: number }

const chars = (sections: readonly PromptComposeSection[]) =>
  sections.reduce((n, s) => n + s.text.length, 0)

/**
 * The full prompt for a third-party model: the engine's full sections, the
 * environment sections as the lean render wrote them (they describe this
 * session), lean-only sections, then the manual. Shared sections stay first.
 */
export const rebuild = (
  lean: readonly PromptComposeSection[],
  full: readonly PromptComposeSection[],
  label: string,
  alias: string,
): PromptComposeSection[] => {
  const leanById = new Map(lean.map((s) => [s.id, s]))
  const base = lean.some((s) => s.id === 'lean_body')
    ? full.map((s) => (s.id.startsWith('env') && leanById.get(s.id)) || s)
    : [...lean]
  const have = new Set(base.map((s) => s.id))
  const extra = lean.filter((s) => !LEAN_COVERED.has(s.id) && !have.has(s.id))
  const all = [...base, ...extra]
  return [
    ...all.filter((s) => s.scope === 'shared'),
    ...all.filter((s) => s.scope !== 'shared'),
    { id: MANUAL_ID, text: manual(label, alias), scope: 'session' },
  ]
}

// Module state lives as long as this load of the module; a reload starts over.
const modelOf = new Map<string, string>()
const failures = new Map<string, { count: number; error: string }>()
/** Notes already given per agent since the person last spoke, so each is said once. */
const noted = new Map<string, Set<string>>()
/** Whether the main loop last ran a third-party model; null before its first step. */
let describedForeign: boolean | null = null
let switched = false
const counts = { sleep: 0, repeat: 0, prefixes: 0, context: 0, relaunch: 0, poll: 0, follow: 0, needsUser: 0, ampersand: 0, notified: 0 }
// Background commands seen starting, per agent, until their notification.
const running = new Map<string, Running[]>()
const RUNNING_TTL = 2 * 60 * 60 * 1000

const runningFor = (scope: string, now: number): Running[] => {
  const list = (running.get(scope) ?? []).filter((r) => now - r.at < RUNNING_TTL)
  running.set(scope, list)
  return list
}
let composed: Composed | undefined

/** The third-party model behind an id, or null when the mod stays out. */
async function foreign($: EngineInterface, model: string): Promise<Model | null> {
  if (!isPasserelle(model)) return null
  if (tierOf(model)) return tierModel($, model)
  const m = await lookup($, model)
  return m.upstream && isAnthropic(m.upstream) ? null : m
}

/** The model a loop runs: the last step's, else the session's. */
async function modelFor($: EngineInterface, agentId: string | undefined): Promise<string> {
  return modelOf.get(agentId ?? MAIN) ?? (await $.session.model())
}

/** The version in plugin.json, for /passerelle. */
async function version($: EngineInterface): Promise<string> {
  try {
    const manifest = JSON.parse(await $.fs.read(`${$.plugin.root}/.claude-plugin/plugin.json`))
    return String(manifest.version ?? '')
  } catch {
    return ''
  }
}

/**
 * One step, minus a held fallback: the chunks pass through as they come,
 * except an answer that opens with Claude Passerelle's marker, which is kept
 * back while the person is asked; the step then goes again, allowed or not.
 */
async function* step(
  $: EngineInterface,
  e: TurnStepInput,
  next: StreamNext<'turn.step'>,
): AsyncGenerator<TurnStepChunk, TurnStepResult> {
  for (let round = 0; ; round++) {
    const stream = next(e)
    const kept: TurnStepChunk[] = []
    let text = ''
    let mode: 'wait' | 'pass' | 'held' = round < 3 ? 'wait' : 'pass'
    try {
      for await (const c of stream) {
        if (mode === 'pass') {
          yield c
          continue
        }
        kept.push(c)
        if (c.kind === 'engine') continue
        if (c.kind === 'text' && c.index === 0) {
          text += c.text
          if (text.startsWith(MARK)) mode = 'held'
          if (mode === 'held' || MARK.startsWith(text)) continue
        }
        if (mode === 'held') continue
        mode = 'pass'
        for (const k of kept.splice(0)) yield k
      }
    } finally {
      setDeclining(false)
    }
    const result = await stream.result
    const held = mode === 'held' ? parseHeld(text) : null
    if (!held) {
      for (const k of kept) yield k
      return result
    }
    const yes = await askHeld($, held)
    // A no sends the step once more, for Claude Passerelle's sentence alone.
    if (!yes) setDeclining(true)
  }
}

export const register: Register = (on) => {
  // Requests to Claude Passerelle say the mod is there, and what the person
  // allowed: only then does it hold a fallback back to ask.
  on('http.fetch', ($, e, next) => {
    if (next.origin.plugin !== 'engine' || !isLocal(e.url)) return next(e)
    return next({ ...e, init: { ...e.init, headers: { ...(e.init?.headers ?? {}), ...confirmHeaders() } } })
  }).catch(($, e, next) => next(e))

  on('session.start', async ($, e, next) => {
    await $.command.register({
      name: 'passerelle',
      description: 'Show what the Claude Passerelle mod does for the current model',
    })
    return next(e)
  })

  on('prompt.compose', async ($, e, next) => {
    const lean = await next(e)
    if (e.traits.includes('bare')) return lean
    const m = await foreign($, e.model)
    if (!m) return lean
    const full = lean.sections.some((s) => s.id === 'lean_body')
      ? (
          await $.prompt.compose({
            ...e,
            model: FULL_FROM,
            promptModel: FULL_FROM,
            traits: e.traits.filter((t) => t !== 'lean'),
          })
        ).sections
      : []
    const sections = rebuild(lean.sections, full, m.label, e.model)
    composed = {
      model: e.model,
      label: m.label,
      leanChars: chars(lean.sections),
      sentChars: chars(sections),
    }
    return { sections }
  }).catch(($, e, next) => next(e))

  // Built-in tool descriptions get the lines Claude models do not need. The
  // engine renders them once per thread, for the model of the session.
  on('tool.describe', async ($, e, next) => {
    const base = await next(e)
    const note = e.provider.plugin === 'engine' ? TOOL_NOTES[e.tool] : undefined
    // After a switch, the new text goes out at once instead of next thread.
    const flush = switched ? { breakPromptCache: true } : {}
    if (!note || !(await foreign($, await modelFor($, undefined)))) return switched ? { ...base, ...flush } : base
    return { ...base, ...flush, description: `${base.description}\n\n${note}` }
  }).catch(($, e, next) => next(e))

  // Which model each loop runs, so tool calls are judged by their own model.
  on('turn.step', async function* ($, e, next) {
    modelOf.set(e.agentId ?? MAIN, e.model)
    if (!e.agentId) {
      const m = await foreign($, e.model).catch(() => null)
      const shown = await servedLabel($, e.model).catch(() => undefined)
      $.ui.status(shown)
      // Switching between Claude and a third-party model mid-thread: render the
      // tool descriptions again, once, for the new kind of model.
      const isForeign = m !== null
      switched = describedForeign !== null && describedForeign !== isForeign
      if (switched) $.ui.invalidate('tool.describe')
      describedForeign = isForeign
    }
    const result = yield* step($, e, next)
    // The answer is in: Claude Passerelle has pinned the model that really served it.
    if (!e.agentId && tierOf(e.model)) {
      const shown = await servedLabel($, e.model).catch(() => undefined)
      $.ui.status(shown)
    }
    return result
  })

  // A new request from the person starts a fresh count of repeated failures;
  // a task notification ends the background commands it names.
  on('prompt.submit', async ($, e, next) => {
    if (e.origin?.kind === 'task-notification') {
      const ended = new Set(endedTasks(e.text ?? ''))
      let ours = false
      for (const [scope, list] of running) {
        ours ||= list.some((r) => ended.has(r.id))
        running.set(scope, list.filter((r) => !ended.has(r.id)))
      }
      if (ours && (await foreign($, await modelFor($, undefined)))) {
        counts.notified++
        return next({ ...e, context: [...(e.context ?? []), NOTE_NOTIFIED] })
      }
    } else {
      failures.clear()
      noted.clear()
    }
    return next(e)
  }).catch(($, e, next) => next(e))

  on('tool.call', async ($, e, next) => {
    if (!(await foreign($, await modelFor($, e.agentId)))) return next(e)

    const agent = e.agentId ?? MAIN
    const now = await $.clock.now()
    const early: string[] = []
    if (e.tool === 'Bash' && e.run_in_background !== true) {
      const command = backgroundFix(e.command)
      if (command) {
        counts.ampersand++
        early.push(NOTE_AMPERSAND)
        e = { ...e, command, run_in_background: true }
      }
    }
    if (e.tool === 'Bash') {
      const jobs = runningFor(agent, now)
      const follow = followDenial(e.command, e.run_in_background === true)
      if (follow) {
        counts.follow++
        return { deny: follow }
      }
      const denial = sleepDenial(e.command, e.run_in_background === true, jobs, now)
      if (denial) {
        counts.sleep++
        return { deny: denial }
      }
      const again = relaunchDenial(e.command, jobs, now)
      if (again) {
        counts.relaunch++
        return { deny: again }
      }
      const job = jobs.at(-1)
      if (job && e.run_in_background !== true && !polledJob(e.command, jobs)) {
        const checks = (job.checks ??= {})
        const sent = (checks[e.command.trim()] = (checks[e.command.trim()] ?? 0) + 1)
        if (sent > MAX_POLLS) {
          counts.poll++
          return { deny: checkDenial(e.command, job, now) }
        }
      }
    }
    if (e.tool === 'Bash' || e.tool === 'Read' || e.tool === 'Grep') {
      const polled = polledJob(JSON.stringify(e), runningFor(agent, now))
      if (polled && ++polled.polls > MAX_POLLS) {
        counts.poll++
        return { deny: pollDenial(polled, now) }
      }
    }

    const scope = `${agent}\u0000`
    const callId = `${scope}${e.tool}\u0000${callKey(e as unknown as Record<string, unknown>)}`
    const failed = failures.get(callId)
    if (failed && failed.count >= MAX_FAILURES) {
      counts.repeat++
      return { deny: repeatDenial(e.tool, failed.count, failed.error) }
    }

    const notes: string[] = [...early]
    let ran
    const fixed = e.tool === 'Edit' ? stripLinePrefixes(e.old_string, e.new_string) : null
    if (e.tool === 'Edit' && fixed) {
      counts.prefixes++
      notes.push(NOTE_PREFIXES)
      ran = await next({ ...e, ...fixed })
    } else {
      ran = await next(e)
    }

    if (e.tool === 'Bash' && ran.deny === undefined) {
      const out = ran.text ?? JSON.stringify(ran.result ?? '')
      const note = needsUserNote(out)
      const seen = noted.get(agent) ?? new Set<string>()
      if (note && !seen.has(note)) {
        seen.add(note)
        noted.set(agent, seen)
        counts.needsUser++
        notes.push(note)
      }
      const id = (ran.result as { backgroundTaskId?: string } | undefined)?.backgroundTaskId
      const job = id ? jobKey(e.command) : null
      if (id && job) {
        const result = ran.result as { backgroundOutputPath?: string; stdout?: string } | undefined
        const output = result?.backgroundOutputPath ?? outputPathOf(`${result?.stdout ?? ''}\n${ran.text ?? ''}`)
        runningFor(agent, now).push({ id, key: job, command: e.command, at: now, output, polls: 0 })
      }
    }

    const wasDenied = ran.deny !== undefined
    if (wasDenied || ran.isError === true) {
      const error = ran.deny ?? ran.text ?? ''
      failures.set(callId, { count: (failed?.count ?? 0) + 1, error })
      if (failures.size > 500) failures.delete(failures.keys().next().value!)
      const hint = contextFor(e.tool, error, wasDenied)
      if (hint) {
        counts.context++
        if (ran.deny !== undefined) return { deny: `${ran.deny}\n\n${hint}` }
        notes.push(hint)
      }
    } else if (!ran.isReadOnly) {
      // Something changed: a call that failed before may now succeed, and a
      // check may now give another answer.
      for (const k of failures.keys()) if (k.startsWith(scope)) failures.delete(k)
      if (e.tool !== 'Bash') for (const job of runningFor(agent, now)) job.checks = {}
    }

    return notes.length > 0 && ran.deny === undefined
      ? { ...ran, context: [...(ran.context ?? []), ...notes] }
      : ran
  }).catch(($, e, next) => next(e))

  on('command.run', { command: 'passerelle' }, async ($) => {
    const model = await $.session.model()
    const m = await foreign($, model).catch(() => null)
    const k = (n: number) => `${(n / 1000).toFixed(1)}k`
    const lines = [`Claude Passerelle mod ${await version($)}`.trim()]
    const served = await servedLabel($, model).catch(() => undefined)
    if (served) lines.push(`Served by: ${served}`)
    if (m) {
      lines.push(
        `Model: ${m.label}${m.upstream ? ` (${m.upstream}${m.host ? ` via ${m.host}` : ''})` : ''}. The mod is active.`,
      )
      if (composed?.model === model)
        lines.push(
          `System prompt: ${k(composed.sentChars)} characters, full prompt and field manual, instead of ${k(composed.leanChars)}.`,
        )
      lines.push(
        `Coaching this session: ${counts.sleep} sleep refused, ${counts.relaunch} relaunch refused, ${counts.poll} polling refused, ${counts.follow} follow refused, ${counts.needsUser} user-only failures noted, ${counts.ampersand} trailing & turned into background, ${counts.notified} completions coached, ${counts.repeat} repeated failure refused, ${counts.prefixes} Edit fixed, ${counts.context} hint added.`,
      )
    } else if (tierOf(model)) {
      lines.push(`Model: ${model}, served by a Claude model right now. The mod stays out.`)
    } else if (isPasserelle(model)) {
      lines.push(`Model: ${model}, a Claude model served through Claude Passerelle. The mod stays out.`)
    } else {
      lines.push(`Model: ${model}, not a Claude Passerelle model. The mod stays out.`)
    }
    return { text: lines.join('\n'), isTextDisplayOnly: true }
  })
}
