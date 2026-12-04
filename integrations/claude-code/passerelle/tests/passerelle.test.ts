import { expect, mock, test } from 'claude-code/testing'
import type { On, PromptComposeSection } from 'claude-code'
import { aliasFor, levelNote } from '../hooks/catalog'
import { isLocal, MARK, parseHeld, question } from '../hooks/confirm'

// What the engine renders, trimmed: the short prompt recent model ids get,
// and the full prompt it still writes for older Claude models.
const LEAN: PromptComposeSection[] = [
  { id: 'lean_body', text: 'LEAN BODY', scope: 'shared' },
  { id: 'pronouns', text: 'PRONOUNS', scope: 'session' },
  { id: 'action_caution', text: 'CAUTION', scope: 'session' },
  { id: 'memory', text: 'SHORT MEMORY', scope: 'session' },
  { id: 'env_info_simple', text: 'ENV OF THIS SESSION', scope: 'session' },
  { id: 'original_games', text: 'GAMES', scope: 'session' },
]
const FULL: PromptComposeSection[] = [
  { id: 'intro', text: 'INTRO', scope: 'shared' },
  { id: 'doing_tasks', text: 'DOING TASKS', scope: 'shared' },
  { id: 'pronouns', text: 'PRONOUNS', scope: 'session' },
  { id: 'memory', text: 'LONG MEMORY', scope: 'session' },
  { id: 'env_info_simple', text: 'ENV OF SONNET 4.5', scope: 'session' },
]

const DEEPSEEK_KEY = 'mistral-1/deepseek-v4.1-flash'
const CLAUDE_KEY = 'openrouter-1/anthropic/claude-sonnet-5-5'

/** The engine beneath the mod: prompts, the catalog file, the session's model. */
async function engine(on: On, sessionModel: string, files: Record<string, string> = {}) {
  mock.env(on, { HOME: '/home/u' })
  mock.clock(on, { now: 1_000_000 })
  const catalog = {
    hosts: {
      'mistral-1': {
        models: [{ key: DEEPSEEK_KEY, label: 'DeepSeek V4.1 Flash', upstream_id: 'deepseek-v4.1-flash', host_id: 'mistral-1' }],
      },
      'openrouter-1': {
        models: [{ key: CLAUDE_KEY, label: 'Claude Sonnet 5.5', upstream_id: 'anthropic/claude-sonnet-5-5', host_id: 'openrouter-1' }],
      },
    },
  }
  on('fs.read', (_, e) => {
    const path = (e as { path: string }).path
    if (path === '/home/u/.local/state/passerelle/models.json') return { value: JSON.stringify(catalog) }
    if (path === '/home/u/.local/state/passerelle/names.json' && !(path in files))
      return { value: JSON.stringify({ hosts: { 'mistral-1': 'Mistral', 'openrouter-1': 'OpenRouter' }, native: { opus: 'claude-opus-5-5' } }) }
    if (path in files) return { value: files[path] }
    if (path.endsWith('/.claude-plugin/plugin.json')) return { value: '{"version":"9.9.9"}' }
    throw new Error(`ENOENT: ${path}`)
  })
  on('session.model', () => ({ value: sessionModel }))
  on('session.id', () => ({ value: 'sess-1' }))
  on('prompt.compose', (_, e) => ({ sections: e.model === 'claude-sonnet-4-5' ? FULL : LEAN }))
  return { deepseek: await aliasFor(DEEPSEEK_KEY), claude: await aliasFor(CLAUDE_KEY) }
}

const compose = (model: string, traits: string[] = ['lean']) => ({
  model,
  promptModel: model,
  traits: traits as never,
  tools: [],
  surfaces: [],
  outputStyle: null,
})

test('a Claude model gets the engine prompt untouched', async ($, on) => {
  await engine(on, 'claude-opus-5-5')
  const { sections } = await $.prompt.compose(compose('claude-opus-5-5'))
  expect(sections).toEqual(LEAN)
})

test('a Claude model served through Passerelle gets the engine prompt untouched', async ($, on) => {
  const { claude } = await engine(on, 'claude-opus-5-5')
  const { sections } = await $.prompt.compose(compose(claude))
  expect(sections).toEqual(LEAN)
})

test('a third-party model gets the full prompt, then the field manual', async ($, on) => {
  const { deepseek } = await engine(on, 'claude-opus-5-5')
  const { sections } = await $.prompt.compose(compose(deepseek))
  expect(sections.map((s) => s.id)).toEqual([
    'intro',
    'doing_tasks',
    'pronouns',
    'memory',
    'env_info_simple',
    'original_games',
    'passerelle:manual',
  ])
  expect(sections.find((s) => s.id === 'memory')?.text).toBe('LONG MEMORY')
  expect(sections.find((s) => s.id === 'env_info_simple')?.text).toBe('ENV OF THIS SESSION')
  const manual = sections.at(-1)!
  expect(manual.scope).toBe('session')
  expect(manual.text).toContain('You are DeepSeek V4.1 Flash, a non-Anthropic model')
})

test('a model missing from the catalog still gets the help, labelled by its alias', async ($, on) => {
  await engine(on, 'claude-opus-5-5')
  const { sections } = await $.prompt.compose(compose('passerelle/claude-00000000'))
  expect(sections.at(-1)?.text).toContain('You are passerelle/claude-00000000,')
  expect(sections[0]?.id).toBe('intro')
})

test('--bare is left alone', async ($, on) => {
  const { deepseek } = await engine(on, 'claude-opus-5-5')
  const { sections } = await $.prompt.compose(compose(deepseek, ['bare']))
  expect(sections).toEqual(LEAN)
})

test('a foreground sleep is refused for a third-party model, with the way to wait', async ($, on) => {
  const deepseek = await aliasFor(DEEPSEEK_KEY)
  await engine(on, deepseek)
  let ran = 0
  on('tool.call', () => (ran++, { result: {} }))
  const res = await $.tool.call({ tool: 'Bash', command: 'sleep 30 && cat build.log' })
  expect(res.deny).toContain('run `cat build.log` now')
  expect(ran).toBe(0)
  await $.tool.call({ tool: 'Bash', command: 'sleep 30', run_in_background: true })
  expect(ran).toBe(1)
})

test('built-in tool descriptions gain notes for a third-party model only', async ($, on) => {
  await engine(on, await aliasFor(DEEPSEEK_KEY))
  on('tool.describe', (_, e) => ({ description: e.description }))
  const engineTool = { plugin: 'engine', tier: 'core' } as never
  const bash = await $.tool.describe({ tool: 'Bash', description: 'Runs a command.', provider: engineTool })
  expect(bash.description).toContain('Runs a command.\n\nAvoid this tool for reading')
  const read = await $.tool.describe({ tool: 'Read', description: 'Reads a file.', provider: engineTool })
  expect(read.description).toBe('Reads a file.')
  const mcp = await $.tool.describe({ tool: 'Bash', description: 'x', provider: { plugin: 'mcp:foo', tier: 'user' } as never })
  expect(mcp.description).toBe('x')
})

test('a Claude session keeps its tool descriptions byte for byte', async ($, on) => {
  await engine(on, 'claude-opus-5-5')
  on('tool.describe', (_, e) => ({ description: e.description }))
  const bash = await $.tool.describe({ tool: 'Bash', description: 'Runs a command.', provider: { plugin: 'engine', tier: 'core' } as never })
  expect(bash).toEqual({ description: 'Runs a command.' })
})

test('a background job is not started twice, and sleep is told to wait for it, until it ends', async ($, on) => {
  await engine(on, await aliasFor(DEEPSEEK_KEY))
  const started: string[] = []
  on('tool.call', (_, e) => {
    if (e.tool === 'Bash') started.push(e.command)
    return e.tool === 'Bash' && e.run_in_background ? { result: { backgroundTaskId: 'b42', stdout: '' } } : { result: {} }
  })
  const contexts: unknown[] = []
  on('prompt.submit', (_, e) => {
    contexts.push(e.context)
    return { text: e.text } as never
  })
  await $.tool.call({ tool: 'Bash', command: './job.sh', run_in_background: true })
  const sleep = await $.tool.call({ tool: 'Bash', command: 'sleep 30 && cat out/report.txt' })
  expect(sleep.deny).toContain('still running in the background (task b42')
  expect(sleep.deny).not.toContain('now')
  const again = await $.tool.call({ tool: 'Bash', command: 'nohup bash /work/job.sh > /dev/null 2>&1 &' })
  expect(again.deny).toContain('already running in the background')
  await $.tool.call({ tool: 'Bash', command: 'cat out/report.txt' })
  expect(started).toEqual(['./job.sh', 'cat out/report.txt'])
  await $.prompt.submit({
    text: '<task-notification><task-id>b42</task-id><status>completed</status></task-notification>',
    origin: { kind: 'task-notification' },
  } as never)
  expect(String(contexts.at(-1))).toContain('Your reply is what the user reads')
  await $.tool.call({ tool: 'Bash', command: './job.sh' })
  expect(started).toEqual(['./job.sh', 'cat out/report.txt', './job.sh'])
  await $.prompt.submit({
    text: '<task-notification><task-id>zz</task-id><status>completed</status></task-notification>',
    origin: { kind: 'task-notification' },
  } as never)
  expect(contexts.at(-1)).toBeUndefined()
})

test('a failure that needs a credential is noted once, other output is not', async ($, on) => {
  await engine(on, await aliasFor(DEEPSEEK_KEY))
  on('tool.call', (_, e) =>
    e.tool === 'Bash' && e.command.includes('pytest')
      ? { isError: true, result: {}, text: 'FAILED tests/test_rates.py - RuntimeError: RATES_API_KEY is not set: ask ops' }
      : { result: {}, text: 'ok' },
  )
  const first = await $.tool.call({ tool: 'Bash', command: 'python -m pytest' })
  expect((first.context ?? []).join(' ')).toContain('needs something only the user has')
  const again = await $.tool.call({ tool: 'Bash', command: 'python -m pytest -x' })
  expect((again.context ?? []).join(' ')).not.toContain('only the user has')
  const plain = await $.tool.call({ tool: 'Bash', command: 'ls' })
  expect(plain.context ?? []).toHaveLength(0)
})

test('a trailing & becomes run_in_background, and the job is then tracked', async ($, on) => {
  await engine(on, await aliasFor(DEEPSEEK_KEY))
  const seen: unknown[] = []
  on('tool.call', (_, e) => {
    if (e.tool === 'Bash') seen.push({ command: e.command, bg: e.run_in_background })
    return e.tool === 'Bash' && e.run_in_background ? { result: { backgroundTaskId: 'b9' } } : { result: {} }
  })
  const started = await $.tool.call({ tool: 'Bash', command: 'nohup ./job.sh > log 2>&1 &' })
  expect(seen[0]).toEqual({ command: './job.sh > log 2>&1', bg: true })
  expect((started.context ?? []).join(' ')).toContain('run_in_background: true instead of a trailing')
  const again = await $.tool.call({ tool: 'Bash', command: 'bash job.sh &' })
  expect(again.deny).toContain('already running in the background')
  const chained = await $.tool.call({ tool: 'Bash', command: 'make && make test' })
  expect(chained.deny).toBeUndefined()
  expect(seen.at(-1)).toEqual({ command: 'make && make test', bg: undefined })
})

test('the same check sent a third time while a job runs is refused, and allowed once it ends', async ($, on) => {
  await engine(on, await aliasFor(DEEPSEEK_KEY))
  on('tool.call', (_, e) =>
    e.tool === 'Bash' && e.run_in_background ? { result: { backgroundTaskId: 'b5' } } : { result: {} },
  )
  on('prompt.submit', (_, e) => ({ text: e.text }) as never)
  await $.tool.call({ tool: 'Bash', command: './job.sh', run_in_background: true })
  await $.tool.call({ tool: 'Bash', command: 'ls -la out/' })
  await $.tool.call({ tool: 'Bash', command: 'ls -la out/' })
  const third = await $.tool.call({ tool: 'Bash', command: 'ls -la out/' })
  expect(third.deny).toContain('will not change before the job ends')
  const other = await $.tool.call({ tool: 'Bash', command: 'git status' })
  expect(other.deny).toBeUndefined()
  await $.tool.call({ tool: 'Edit', file_path: '/w/a.py', old_string: 'a', new_string: 'b' })
  const changed = await $.tool.call({ tool: 'Bash', command: 'ls -la out/' })
  expect(changed.deny).toBeUndefined()
  await $.prompt.submit({ text: '<task-id>b5</task-id>', origin: { kind: 'task-notification' } } as never)
  const after = await $.tool.call({ tool: 'Bash', command: 'ls -la out/' })
  expect(after.deny).toBeUndefined()
})

test('a foreground tail -f is refused, a bounded tail is not', async ($, on) => {
  await engine(on, await aliasFor(DEEPSEEK_KEY))
  on('tool.call', () => ({ result: {} }))
  const follow = await $.tool.call({ tool: 'Bash', command: 'tail -f /t/tasks/b7.output' })
  expect(follow.deny).toContain('never ends by itself')
  const piped = await $.tool.call({ tool: 'Bash', command: 'cd /t && tail -F log.txt | grep done' })
  expect(piped.deny).toContain('never ends by itself')
  const bounded = await $.tool.call({ tool: 'Bash', command: 'tail -n 20 /t/tasks/b7.output' })
  expect(bounded.deny).toBeUndefined()
  const bg = await $.tool.call({ tool: 'Bash', command: 'tail -f app.log', run_in_background: true })
  expect(bg.deny).toBeUndefined()
})

test('reading a running job\'s output a third time is refused', async ($, on) => {
  await engine(on, await aliasFor(DEEPSEEK_KEY))
  let reads = 0
  on('tool.call', (_, e) => {
    if (e.tool === 'Bash' && e.run_in_background)
      return { result: { backgroundTaskId: 'b7', stdout: 'Command running in background with ID: b7. Output is being written to: /t/tasks/b7.output' } }
    if (e.tool === 'Read' || e.tool === 'Bash') reads++
    return { result: {} }
  })
  await $.tool.call({ tool: 'Bash', command: './build.sh', run_in_background: true })
  await $.tool.call({ tool: 'Read', file_path: '/t/tasks/b7.output' })
  await $.tool.call({ tool: 'Bash', command: 'tail -5 /t/tasks/b7.output' })
  const third = await $.tool.call({ tool: 'Bash', command: 'cat /t/tasks/b7.output' })
  expect(third.deny).toContain('Polling does not make it finish sooner')
  expect(reads).toBe(2)
})

test('a Claude session keeps its sleep', async ($, on) => {
  await engine(on, 'claude-opus-5-5')
  let ran = 0
  on('tool.call', () => (ran++, { result: {} }))
  await $.tool.call({ tool: 'Bash', command: 'sleep 30' })
  expect(ran).toBe(1)
})

test('Read line-number prefixes are stripped from an Edit, with a note', async ($, on) => {
  await engine(on, await aliasFor(DEEPSEEK_KEY))
  const seen: string[] = []
  on('tool.call', (_, e) => {
    if (e.tool === 'Edit') seen.push(e.old_string, e.new_string)
    return { result: {} }
  })
  const res = await $.tool.call({
    tool: 'Edit',
    file_path: '/x.ts',
    old_string: '    12\tconst a = 1\n    13\tconst b = 2',
    new_string: '    12\tconst a = 10\n    13\tconst b = 2',
  })
  expect(seen).toEqual(['const a = 1\nconst b = 2', 'const a = 10\nconst b = 2'])
  expect(res.context?.some((c) => c.includes('removed the Read line-number prefixes'))).toBe(true)
})

test('the same failing call is refused the third time, until something changes', async ($, on) => {
  await engine(on, await aliasFor(DEEPSEEK_KEY))
  let ran = 0
  on('tool.call', (_, e) => {
    ran++
    if (e.tool === 'Bash' && e.command === 'make') return { result: 'boom', isError: true, text: 'make: *** boom' }
    return { result: {} }
  })
  await $.tool.call({ tool: 'Bash', command: 'make' })
  await $.tool.call({ tool: 'Bash', command: 'make' })
  const third = await $.tool.call({ tool: 'Bash', command: 'make' })
  expect(ran).toBe(2)
  expect(third.deny).toContain('already failed 2 times')
  await $.tool.call({ tool: 'Edit', file_path: '/Makefile', old_string: 'a', new_string: 'b' })
  await $.tool.call({ tool: 'Bash', command: 'make' })
  expect(ran).toBe(4)
})

test('an Edit that misses gets the way to fix it', async ($, on) => {
  await engine(on, await aliasFor(DEEPSEEK_KEY))
  on('tool.call', () => ({
    result: 'err',
    isError: true,
    text: 'String to replace not found in file.',
  }))
  const res = await $.tool.call({ tool: 'Edit', file_path: '/x', old_string: 'q', new_string: 'r' })
  expect(res.context?.some((c) => c.includes('Read the region again'))).toBe(true)
})

test('/passerelle says what the mod does', async ($, on) => {
  const deepseek = await aliasFor(DEEPSEEK_KEY)
  await engine(on, deepseek)
  await $.prompt.compose(compose(deepseek))
  const { text } = await $.command.run({
    command: 'passerelle',
    args: '',
    origin: { kind: 'composer' },
    presentation: { isFullscreen: false, columns: 100 },
  })
  expect(text).toContain('Passerelle mod 9.9.9')
  expect(text).toContain('DeepSeek V4.1 Flash (deepseek-v4.1-flash via mistral-1). The mod is active.')
  expect(text).toContain('System prompt:')
})

// ---------- tier rows ----------
const ROW = 'passerelle/tier/opus-auto'
const QUOTA = '/home/u/.local/state/passerelle/quota.json'
const PINS = '/home/u/.local/state/passerelle/pins.json'
const CONFIG = '/home/u/.config/passerelle/config.toml'
const rejected = (resetsAt: number) => JSON.stringify({ status: 'rejected', resets_at: resetsAt })
const coached = (ids: string[]) => ids.includes('intro') && ids.length > LEAN.length

test('a tier row served by Claude while the quota lasts gets the engine prompt untouched', async ($, on) => {
  await engine(on, ROW, { [QUOTA]: JSON.stringify({ status: 'allowed_warning' }) })
  const { sections } = await $.prompt.compose(compose(ROW))
  expect(sections).toEqual(LEAN)
})

test('a tier row gets the help once the Claude quota is spent', async ($, on) => {
  await engine(on, ROW, { [QUOTA]: rejected(2_000_000) })
  const { sections } = await $.prompt.compose(compose(ROW))
  expect(coached(sections.map((s) => s.id))).toBe(true)
})

test('a spent quota whose reset has passed counts as Claude again', async ($, on) => {
  await engine(on, ROW, { [QUOTA]: rejected(500_000) })
  const { sections } = await $.prompt.compose(compose(ROW))
  expect(sections).toEqual(LEAN)
})

test('a tier row pinned to a Claude model through another host stays untouched', async ($, on) => {
  await engine(on, ROW, { [QUOTA]: rejected(2_000_000), [PINS]: JSON.stringify([{ session: 'sess-1', row: ROW, key: CLAUDE_KEY }]) })
  const { sections } = await $.prompt.compose(compose(ROW))
  expect(sections).toEqual(LEAN)
})

test('a tier row pinned to a third-party model gets the help', async ($, on) => {
  await engine(on, ROW, { [QUOTA]: rejected(2_000_000), [PINS]: JSON.stringify([{ session: 'sess-1', row: ROW, key: DEEPSEEK_KEY }]) })
  const { sections } = await $.prompt.compose(compose(ROW))
  expect(coached(sections.map((s) => s.id))).toBe(true)
})

test('with Claude first turned off, a tier row always gets the help', async ($, on) => {
  await engine(on, ROW, { [QUOTA]: JSON.stringify({ status: 'allowed' }), [CONFIG]: '[picker]\nmode = "manual"\n\n[tier_rows]\nenabled = true\nclaude_first = false\n' })
  const { sections } = await $.prompt.compose(compose(ROW))
  expect(coached(sections.map((s) => s.id))).toBe(true)
})

test('a tier row gets the help while Claude is paused by a refusal without quota headers', async ($, on) => {
  await engine(on, ROW, { [QUOTA]: JSON.stringify({ status: 'allowed' }), '/home/u/.local/state/passerelle/pauses.json': JSON.stringify([{ key: 'anthropic', until: 2_000_000 }]) })
  const { sections } = await $.prompt.compose(compose(ROW))
  expect(coached(sections.map((s) => s.id))).toBe(true)
})

// ---------- status line ----------
const served = async ($: Parameters<Parameters<typeof test>[1]>[0]) => {
  const { text } = await $.command.run({
    command: 'passerelle',
    args: '',
    origin: { kind: 'composer' },
    presentation: { isFullscreen: false, columns: 100 },
  })
  return text.split('\n').find((l: string) => l.startsWith('Served by: '))?.slice('Served by: '.length)
}

test('a tier row names the model that really served it', async ($, on) => {
  await engine(on, ROW, { [PINS]: JSON.stringify([{ session: 'sess-1', row: ROW, key: DEEPSEEK_KEY }]) })
  expect(await served($)).toBe('Opus tier → DeepSeek V4.1 Flash · Mistral')
})

test('a tier row says Claude when Claude served it', async ($, on) => {
  await engine(on, ROW, { [PINS]: JSON.stringify([{ session: 'sess-1', row: ROW, key: 'anthropic' }]) })
  expect(await served($)).toBe('Opus tier → Claude Opus 5.5')
})

test('before any answer, a tier row shows what it would pick', async ($, on) => {
  await engine(on, ROW, { [QUOTA]: JSON.stringify({ status: 'allowed' }) })
  expect(await served($)).toBe('Opus tier → Claude Opus 5.5')
})

test('a plain alias shows its model and host, a native model nothing', async ($, on) => {
  const deepseek = await aliasFor(DEEPSEEK_KEY)
  await engine(on, deepseek)
  expect(await served($)).toBe('DeepSeek V4.1 Flash · Mistral')
})

test('a native model shows no served-by line', async ($, on) => {
  await engine(on, 'claude-opus-5-5')
  expect(await served($)).toBe(undefined)
})

test('the ids from before 0.2 still work: hashed alias and claude-tier row', async ($, on) => {
  const { deepseek } = await engine(on, 'passerelle/claude-tier-opus-auto', { [PINS]: JSON.stringify([{ session: 'sess-1', row: ROW, key: DEEPSEEK_KEY }]) })
  expect(await served($)).toBe('Opus tier → DeepSeek V4.1 Flash · Mistral')
  const { sections } = await $.prompt.compose(compose(deepseek))
  expect(coached(sections.map((s) => s.id))).toBe(true)
})

test('a readable alias resolves to its model', async ($, on) => {
  await engine(on, 'passerelle/mistral-1/deepseek-v4.1-flash')
  expect(await served($)).toBe('DeepSeek V4.1 Flash · Mistral')
})

test('a held fallback is read from its marker and asked in the app language', async () => {
  const held = parseHeld(
    `${MARK}{"tier":"fable","row":"passerelle/tier/fable-auto","fit":"below","level":"opus","label":"GPT-6.2 Astra","host":"OpenRouter","key":"or/x","resets_at":null,"language":"fr"}⟦/passerelle⟧\n\nClaude Passerelle : …`,
  )
  expect(held?.fit).toBe('below')
  expect(question(held!).text).toBe('Le tier Fable continuerait avec GPT-6.2 Astra (OpenRouter), niveau Opus, en dessous du tier. Continuer ?')
  expect(parseHeld('Hello')).toBe(null)
  expect(isLocal('http://127.0.0.1:8790/v1/messages?beta=true')).toBe(true)
  expect(isLocal('https://api.anthropic.com/v1/messages')).toBe(false)
})

test('the status line says where a model stands when it is off the tier', async () => {
  expect(levelNote('fable', 'opus')).toBe(' (Opus level)')
  expect(levelNote('haiku', 'none')).toBe(' (below every tier)')
  expect(levelNote('opus', 'opus')).toBe('')
  expect(levelNote('opus', undefined)).toBe('')
})
