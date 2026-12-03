// Who is behind a `passerelle/claude-<hash>` alias. Passerelle derives the
// alias as the first 8 hex digits of SHA-256(model key) (projection.rs,
// `alias_for`); the catalog cache lists every key with its label and upstream
// id. Reading it never blocks the mod: when the file is missing or unreadable
// the alias is still treated as a third-party model, labelled by its alias.

import type { EngineInterface } from 'claude-code'

export type Model = {
  alias: string
  label: string
  /** The provider's model id; empty when the catalog could not be read. */
  upstream: string
  host: string
}

type Entry = { key?: string; label?: string; upstream_id?: string; host_id?: string }
type Catalog = { hosts?: Record<string, { models?: Entry[] }> }

export const isPasserelle = (model: string): boolean => model.startsWith('passerelle/')

/** projection.rs `is_anthropic_model`: Claude served through a foreign host. */
export const isAnthropic = (upstream: string): boolean => {
  const id = upstream.toLowerCase()
  return id.startsWith('anthropic/') || id.startsWith('claude') || id.includes('/claude')
}

export const aliasFor = async (key: string): Promise<string> => {
  const digest = await crypto.subtle.digest('SHA-256', new TextEncoder().encode(key))
  const hex = Array.from(new Uint8Array(digest).slice(0, 4), (b) =>
    b.toString(16).padStart(2, '0'),
  ).join('')
  return `passerelle/claude-${hex}`
}

/** Passerelle's state folders on each platform, most specific first (paths.rs). */
async function stateDirs($: EngineInterface): Promise<string[]> {
  const [state, xdg, home, local] = await Promise.all([
    $.env.get('PASSERELLE_STATE'),
    $.env.get('XDG_STATE_HOME'),
    $.env.get('HOME'),
    $.env.get('LOCALAPPDATA'),
  ])
  const dirs = [
    state,
    xdg && `${xdg}/passerelle`,
    home && `${home}/.local/state/passerelle`,
    home && `${home}/Library/Application Support/Passerelle`,
    local && `${local}/Passerelle`,
  ]
  return dirs.filter((d): d is string => !!d)
}

/** Passerelle's config folders on each platform (paths.rs). */
async function configDirs($: EngineInterface): Promise<string[]> {
  const [config, xdg, home, appdata] = await Promise.all([
    $.env.get('PASSERELLE_CONFIG'),
    $.env.get('XDG_CONFIG_HOME'),
    $.env.get('HOME'),
    $.env.get('APPDATA'),
  ])
  const dirs = [
    config,
    xdg && `${xdg}/passerelle`,
    home && `${home}/.config/passerelle`,
    home && `${home}/Library/Application Support/Passerelle`,
    appdata && `${appdata}/Passerelle`,
  ]
  return dirs.filter((d): d is string => !!d)
}

async function catalogPaths($: EngineInterface): Promise<string[]> {
  return (await stateDirs($)).map((d) => `${d}/models.json`)
}

async function readFirst($: EngineInterface, paths: string[]): Promise<string | null> {
  for (const path of paths) {
    try {
      return await $.fs.read(path)
    } catch {
      continue
    }
  }
  return null
}

const RETRY_MS = 60_000

let byAlias = new Map<string, Model>()
let byKey = new Map<string, Model>()
let loadedAt = -Infinity
let loading: Promise<void> | undefined

async function load($: EngineInterface): Promise<void> {
    for (const path of await catalogPaths($)) {
      let text: string
      try {
        text = await $.fs.read(path)
      } catch {
        continue
      }
      const catalog = JSON.parse(text) as Catalog
      const next = new Map<string, Model>()
      const keys = new Map<string, Model>()
      for (const [hostId, host] of Object.entries(catalog.hosts ?? {})) {
        for (const m of host.models ?? []) {
          if (!m.key) continue
          const alias = await aliasFor(m.key)
          const model = {
            alias,
            label: m.label || m.upstream_id || alias,
            upstream: m.upstream_id ?? '',
            host: m.host_id ?? hostId,
          }
          next.set(alias, model)
          keys.set(m.key, model)
        }
      }
      byAlias = next
      byKey = keys
      return
    }
  }

/** The model behind an alias; reloads the catalog at most once a minute on a miss. */
export async function lookup($: EngineInterface, alias: string): Promise<Model> {
    const known = byAlias.get(alias)
    if (known) return known
    const now = await $.clock.now()
    if (now - loadedAt >= RETRY_MS) {
      loadedAt = now
      loading ??= load($)
        .catch(() => {})
        .finally(() => {
          loading = undefined
        })
    }
    if (loading) await loading
    return byAlias.get(alias) ?? { alias, label: alias, upstream: '', host: '' }
}

// ---------- tier rows ----------
// `passerelle/claude-tier-<tier>-<auto|handpicked>` is not one model: Passerelle
// serves it with the tier's official Claude model while the Claude Code quota
// lasts, then with the session's pinned fallback, then down the ranked list
// (docs/TIERS-CONTRACT.md). The mod stays out whenever a Claude model answers.

const TIER_ROW = /^passerelle\/claude-tier-(fable|opus|sonnet|haiku)-(auto|handpicked)$/

export const tierOf = (model: string): string | null => TIER_ROW.exec(model)?.[1] ?? null

type Quota = { status?: string; resets_at?: number | null }
type Pin = { session?: string; row?: string; key?: string }

/** `[tier_rows] claude_first` from config.toml; true when absent. */
const claudeFirst = (toml: string | null): boolean => {
  const section = toml?.split(/^\[tier_rows\]\s*$/m)[1]?.split(/^\[/m)[0] ?? ''
  return !/^\s*claude_first\s*=\s*false\b/m.test(section)
}

/**
 * The model serving a tier row for this session now, or null when it is the
 * official Claude model (or a Claude model through another host).
 */
export async function tierModel($: EngineInterface, row: string): Promise<Model | null> {
  const tier = tierOf(row)
  if (!tier) return null
  const [states, configs, now] = await Promise.all([stateDirs($), configDirs($), $.clock.now()])
  const [quotaText, toml, pinsText, pausesText] = await Promise.all([
    readFirst($, states.map((d) => `${d}/quota.json`)),
    readFirst($, configs.map((d) => `${d}/config.toml`)),
    readFirst($, states.map((d) => `${d}/pins.json`)),
    readFirst($, states.map((d) => `${d}/pauses.json`)),
  ])
  let quota: Quota = {}
  try {
    quota = quotaText ? (JSON.parse(quotaText) as Quota) : {}
  } catch {}
  const rejected = quota.status === 'rejected' && (!quota.resets_at || quota.resets_at > now)
  // A refusal without quota headers (a bare 429) pauses Claude too.
  let paused = false
  try {
    const pauses = pausesText ? (JSON.parse(pausesText) as { key?: string; until?: number }[]) : []
    paused = Array.isArray(pauses) && pauses.some((p) => p.key === 'anthropic' && (p.until ?? 0) > now)
  } catch {}
  if (claudeFirst(toml) && !rejected && !paused) return null
  const name = `${tier[0].toUpperCase()}${tier.slice(1)} tier`
  let pins: Pin[] = []
  try {
    const parsed = pinsText ? JSON.parse(pinsText) : []
    pins = Array.isArray(parsed) ? parsed : Object.values(parsed)
  } catch {}
  const session = await $.session.id()
  const key = pins.find((p) => p.session === session && p.row === row)?.key
  if (key && key !== 'native' && key !== 'anthropic') {
    if (!byKey.has(key)) await lookup($, row)
    const m = byKey.get(key)
    if (m && m.upstream && isAnthropic(m.upstream)) return null
    if (m) return { ...m, alias: row, label: `${m.label} (Passerelle ${name})` }
  }
  return { alias: row, label: `Passerelle ${name}`, upstream: '', host: '' }
}

/** "openrouter-26c6d6ad" → "openrouter". */
const hostName = (host: string): string => host.replace(/-[0-9a-f]+$/, '')

const TIER_LABEL = (tier: string): string => `${tier[0].toUpperCase()}${tier.slice(1)}`

/**
 * What the status line shows for a `passerelle/*` model: the row, then the
 * model that really answers it. For a tier row this is the session's pin,
 * which Passerelle rewrites each time a request is served; before the first
 * answer, the model it would pick now.
 */
export async function servedLabel($: EngineInterface, model: string): Promise<string | undefined> {
  if (!isPasserelle(model)) return undefined
  const tier = tierOf(model)
  if (!tier) {
    const m = await lookup($, model)
    return m.host ? `${m.label} · ${hostName(m.host)}` : m.label
  }
  const row = `${TIER_LABEL(tier)} tier${model.endsWith('-handpicked') ? ' (handpicked)' : ''}`
  const states = await stateDirs($)
  const pinsText = await readFirst($, states.map((d) => `${d}/pins.json`))
  let key: string | undefined
  try {
    const parsed = pinsText ? JSON.parse(pinsText) : []
    const pins = (Array.isArray(parsed) ? parsed : Object.values(parsed)) as Pin[]
    const session = await $.session.id()
    key = pins.find((p) => p.session === session && p.row === model)?.key
  } catch {}
  if (key === 'anthropic' || key === 'native') return `${row} → Claude ${TIER_LABEL(tier)}`
  if (key) {
    if (!byKey.has(key)) await lookup($, model)
    const m = byKey.get(key)
    return `${row} → ${m ? `${m.label} · ${hostName(m.host)}` : key}`
  }
  const next = await tierModel($, model)
  return next ? `${row} → ${next.label}` : `${row} → Claude ${TIER_LABEL(tier)}`
}
