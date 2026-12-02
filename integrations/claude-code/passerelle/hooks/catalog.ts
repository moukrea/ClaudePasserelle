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

/** Where Passerelle keeps models.json on each platform (paths.rs). */
async function catalogPaths($: EngineInterface): Promise<string[]> {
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
  return dirs.filter((d): d is string => !!d).map((d) => `${d}/models.json`)
}

const RETRY_MS = 60_000

let byAlias = new Map<string, Model>()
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
      for (const [hostId, host] of Object.entries(catalog.hosts ?? {})) {
        for (const m of host.models ?? []) {
          if (!m.key) continue
          const alias = await aliasFor(m.key)
          next.set(alias, {
            alias,
            label: m.label || m.upstream_id || alias,
            upstream: m.upstream_id ?? '',
            host: m.host_id ?? hostId,
          })
        }
      }
      byAlias = next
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
