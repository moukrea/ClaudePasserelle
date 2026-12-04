// Who is behind a `passerelle/<provider>/<model id>` alias (projection.rs,
// `alias_for`; before 0.2 it was `passerelle/claude-<first 8 hex of
// SHA-256(model key)>`, still understood). The catalog cache lists every key
// with its label and upstream id; names.json adds host names and which key
// each /model id serves. Reading it never blocks the mod: when the file is missing or unreadable
// the alias is still treated as a third-party model, labelled by its alias.

import type { EngineInterface } from 'claude-code'

export type Model = {
  alias: string
  label: string
  /** The provider's model id; empty when the catalog could not be read. */
  upstream: string
  host: string
  /** The host's own name ("OpenRouter"), when names.json gives it. */
  hostLabel?: string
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
let native: Record<string, string> = {}
let loadedAt = -Infinity
let loading: Promise<void> | undefined

/** projection.rs `host_slug`: the host id without its 8-hex suffix. */
export const hostSlug = (hostId: string): string => {
  const m = /^(.+)-([0-9a-f]{8})$/.exec(hostId)
  return m ? m[1] : hostId
}

/** projection.rs `alias_for`: `passerelle/<provider>/<model id>`. */
export const readableAlias = (key: string): string => {
  const slash = key.indexOf('/')
  return slash < 0 ? `passerelle/${key}/` : `passerelle/${hostSlug(key.slice(0, slash))}/${key.slice(slash + 1)}`
}

/** "OpenAI: GPT-6 Astra" → "GPT-6 Astra". */
export const cleanLabel = (label: string): string => label.replace(/^[^:]{1,40}:\s+/, '')

/** "claude-opus-5-5" → "Claude Opus 5.5". */
export const claudeName = (id: string): string => {
  const m = /^claude-([a-z]+)-(\d+)(?:-(\d+))?/.exec(id)
  return m ? `Claude ${m[1][0].toUpperCase()}${m[1].slice(1)} ${m[2]}${m[3] ? `.${m[3]}` : ''}` : id
}

type Names = { hosts?: Record<string, string>; native?: Record<string, string>; aliases?: Record<string, string> }

async function load($: EngineInterface): Promise<void> {
  const states = await stateDirs($)
  const [catalogText, namesText] = await Promise.all([
    readFirst($, states.map((d) => `${d}/models.json`)),
    readFirst($, states.map((d) => `${d}/names.json`)),
  ])
  let names: Names = {}
  try {
    names = namesText ? (JSON.parse(namesText) as Names) : {}
  } catch {}
  if (!catalogText) return
  const catalog = JSON.parse(catalogText) as Catalog
  const next = new Map<string, Model>()
  const keys = new Map<string, Model>()
  for (const [hostId, host] of Object.entries(catalog.hosts ?? {})) {
    for (const m of host.models ?? []) {
      if (!m.key) continue
      const hid = m.host_id ?? hostId
      const model: Model = {
        alias: readableAlias(m.key),
        label: cleanLabel(m.label || m.upstream_id || m.key),
        upstream: m.upstream_id ?? '',
        host: hid,
        hostLabel: names.hosts?.[hid],
      }
      keys.set(m.key, model)
      next.set(model.alias, model)
      next.set(`passerelle/${m.key}`, model)
      next.set(await aliasFor(m.key), model)
    }
  }
  // The daemon's own table wins: it names a second host of a provider apart.
  for (const [alias, key] of Object.entries(names.aliases ?? {})) {
    const model = keys.get(key)
    if (model) next.set(alias, { ...model, alias })
  }
  byAlias = next
  byKey = keys
  native = names.native ?? {}
}

async function ensureLoaded($: EngineInterface, hit: () => boolean): Promise<void> {
  if (hit()) return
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
}

/** The model behind an alias; reloads the catalog at most once a minute on a miss. */
export async function lookup($: EngineInterface, alias: string): Promise<Model> {
  await ensureLoaded($, () => byAlias.has(alias))
  return byAlias.get(alias) ?? { alias, label: alias, upstream: '', host: '' }
}

async function byCatalogKey($: EngineInterface, key: string): Promise<Model | undefined> {
  await ensureLoaded($, () => byKey.has(key))
  return byKey.get(key)
}

/** "GPT-6 Astra · OpenRouter": a model as a person names it. */
const spoken = (m: Model): string => {
  const host = m.hostLabel || hostSlug(m.host)
  return host ? `${m.label} · ${host}` : m.label
}

// ---------- tier rows ----------
// `passerelle/tier/<tier>-<auto|handpicked>` (before 0.2,
// `passerelle/claude-tier-<tier>-<mode>`) is not one model: Passerelle serves
// it with the tier's official Claude model while the Claude Code quota lasts,
// then with the session's pinned fallback, then down the ranked list
// (docs/TIERS-CONTRACT.md). The mod stays out whenever a Claude model answers.

const TIER_ROW = /^passerelle\/(?:tier\/|claude-tier-)(fable|opus|sonnet|haiku)-(auto|handpicked)$/

export const tierOf = (model: string): string | null => TIER_ROW.exec(model)?.[1] ?? null

/** "opus-auto", whichever form names the row. */
const rowId = (model: string | undefined): string | null => {
  const m = TIER_ROW.exec(model ?? '')
  return m ? `${m[1]}-${m[2]}` : null
}

type Quota = { status?: string; resets_at?: number | null }
type Pin = { session?: string; row?: string; key?: string; level?: string }

/** `[tier_rows] claude_first` from config.toml; true when absent. */
const claudeFirst = (toml: string | null): boolean => {
  const section = toml?.split(/^\[tier_rows\]\s*$/m)[1]?.split(/^\[/m)[0] ?? ''
  return !/^\s*claude_first\s*=\s*false\b/m.test(section)
}

/** This session's pin on a row, if any: the catalog key and its tier level. */
async function pinOf($: EngineInterface, row: string): Promise<Pin | undefined> {
  const states = await stateDirs($)
  const text = await readFirst($, states.map((d) => `${d}/pins.json`))
  try {
    const parsed = text ? JSON.parse(text) : []
    const pins = (Array.isArray(parsed) ? parsed : Object.values(parsed)) as Pin[]
    const session = await $.session.id()
    const id = rowId(row)
    return pins.find((p) => p.session === session && rowId(p.row) === id)
  } catch {
    return undefined
  }
}

/**
 * Where the model stands when it is not at the tier's level: "Opus level",
 * "below every tier"; nothing at the tier's own level or when unknown.
 */
export const levelNote = (tier: string, level: string | undefined): string => {
  if (!level || level === tier) return ''
  if (level === 'none') return ' (below every tier)'
  return ` (${level.charAt(0).toUpperCase()}${level.slice(1)} level)`
}

const isNativeKey = (key: string | undefined): boolean => key === 'anthropic' || key === 'native'

/** The official Claude model of a tier, in words ("Claude Opus 5.5"). */
async function nativeName($: EngineInterface, tier: string): Promise<string> {
  await ensureLoaded($, () => !!native[tier])
  return native[tier] ? claudeName(native[tier]) : `Claude ${tier[0].toUpperCase()}${tier.slice(1)}`
}

/**
 * The model serving a tier row for this session now, or null when it is the
 * official Claude model (or a Claude model through another host).
 */
export async function tierModel($: EngineInterface, row: string): Promise<Model | null> {
  const tier = tierOf(row)
  if (!tier) return null
  const [states, configs, now] = await Promise.all([stateDirs($), configDirs($), $.clock.now()])
  const [quotaText, toml, pausesText] = await Promise.all([
    readFirst($, states.map((d) => `${d}/quota.json`)),
    readFirst($, configs.map((d) => `${d}/config.toml`)),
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
  const key = (await pinOf($, row))?.key
  if (key && !isNativeKey(key)) {
    const m = await byCatalogKey($, key)
    if (m && m.upstream && isAnthropic(m.upstream)) return null
    if (m) return { ...m, alias: row, label: `${m.label} (Passerelle ${name})` }
  }
  return { alias: row, label: `Passerelle ${name}`, upstream: '', host: '' }
}

/**
 * What the status line shows for a `passerelle/*` model, in words: the row,
 * then the model that really answers it ("Opus tier → GPT-6 Astra · OpenRouter").
 * For a tier row this is the session's pin, which Passerelle rewrites each
 * time a request is served; before the first answer, what it would pick now.
 */
export async function servedLabel($: EngineInterface, model: string): Promise<string | undefined> {
  if (!isPasserelle(model)) return undefined
  const tier = tierOf(model)
  if (!tier) return spoken(await lookup($, model))
  const row = `${tier[0].toUpperCase()}${tier.slice(1)} tier${model.endsWith('-handpicked') ? ' (handpicked)' : ''}`
  const pin = await pinOf($, model)
  const key = pin?.key
  if (isNativeKey(key)) return `${row} → ${await nativeName($, tier)}`
  if (key) {
    const m = await byCatalogKey($, key)
    return `${row} → ${m ? spoken(m) : key}${levelNote(tier, pin?.level)}`
  }
  const next = await tierModel($, model)
  return `${row} → ${next ? next.label.replace(/^Passerelle .*/, 'next in the list') : await nativeName($, tier)}`
}
