// Fallbacks the person OKs first. Claude Passerelle holds a tier row's fallback
// back when its settings say so and this mod is there to ask: it answers with
// a marker instead of sending the request. The mod sees the marker, asks the
// person, and sends the step again, with the kinds of fallback the person
// allowed (or a no) in headers only Claude Passerelle reads.

import type { EngineInterface } from 'claude-code'

export const MARK = '⟦passerelle:confirm⟧'
const END = '⟦/passerelle⟧'

export type Fit = 'equivalent' | 'below' | 'out'

export type Held = {
  tier: string
  row: string
  fit: Fit
  level: string
  label: string
  host: string
  key: string
  resets_at?: number | null
  after?: string | null
  language?: string
}

/** The fallback a marked answer holds back, or null when it is not one. */
export function parseHeld(text: string): Held | null {
  if (!text.startsWith(MARK)) return null
  const end = text.indexOf(END)
  if (end < 0) return null
  try {
    const held = JSON.parse(text.slice(MARK.length, end)) as Held
    return held && typeof held.fit === 'string' ? held : null
  } catch {
    return null
  }
}

/** Kinds of fallback allowed for the rest of this session. */
export const allowed = new Set<Fit>()
/** Set while a step is sent again after a no. */
export let declining = false

/** The headers a model request to Claude Passerelle carries. */
export function headers(): Record<string, string> {
  const out: Record<string, string> = { 'x-passerelle-mod': '1' }
  if (allowed.size) out['x-passerelle-allow'] = [...allowed].join(',')
  if (declining) out['x-passerelle-decline'] = '1'
  return out
}

/** Only requests to a local Claude Passerelle carry them. */
export const isLocal = (url: string): boolean =>
  /^https?:\/\/(127\.0\.0\.1|localhost|\[::1\])(:\d+)?\/v1\/messages/.test(url)

const cap = (s: string) => s.charAt(0).toUpperCase() + s.slice(1)
const clock = (ms: number) => {
  const d = new Date(ms)
  return `${String(d.getHours()).padStart(2, '0')}:${String(d.getMinutes()).padStart(2, '0')}`
}

/** The question, in the language of Claude Passerelle's app. */
export function question(held: Held): { text: string; yes: string; no: string } {
  const fr = held.language === 'fr'
  const tier = cap(held.tier)
  const model = `${held.label} (${held.host})`
  const why = held.resets_at
    ? fr
      ? `Quota Claude atteint (reprise à ${clock(held.resets_at)}). `
      : `Claude quota reached (back at ${clock(held.resets_at)}). `
    : ''
  const where = {
    equivalent: fr ? 'un modèle tiers du même niveau' : 'a third-party model of the same level',
    below: fr ? `niveau ${cap(held.level)}, en dessous du tier` : `${cap(held.level)} level, below the tier`,
    out: fr ? 'en dessous de tous les tiers' : 'below every tier',
  }[held.fit]
  return fr
    ? { text: `${why}Le tier ${tier} continuerait avec ${model}, ${where}. Continuer ?`, yes: 'Oui, pour cette session', no: 'Non, arrêter' }
    : { text: `${why}The ${tier} tier would go on with ${model}, ${where}. Go on?`, yes: 'Yes, for this session', no: 'No, stop' }
}

const pending = new Map<Fit, Promise<boolean>>()

/** Asks once per kind of fallback, however many loops hit it at the same time. */
export function ask($: EngineInterface, held: Held): Promise<boolean> {
  if (allowed.has(held.fit)) return Promise.resolve(true)
  let answer = pending.get(held.fit)
  if (!answer) {
    const q = question(held)
    answer = $.ui
      .ask(q.text, { options: [q.yes, q.no], header: 'Passerelle' })
      .then((chosen) => chosen === q.yes)
      .catch(() => false)
      .then((yes) => {
        if (yes) allowed.add(held.fit)
        return yes
      })
      .finally(() => pending.delete(held.fit))
    pending.set(held.fit, answer)
  }
  return answer
}

/** The no header goes on the requests sent while it is set. */
export function setDeclining(on: boolean): void {
  declining = on
}
