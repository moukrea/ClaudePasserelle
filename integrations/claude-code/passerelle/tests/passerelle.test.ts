import { expect, mock, test } from 'claude-code/testing'
import type { On, PromptComposeSection } from 'claude-code'
import { aliasFor } from '../hooks/catalog'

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
async function engine(on: On, sessionModel: string) {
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
    if (path.endsWith('/.claude-plugin/plugin.json')) return { value: '{"version":"9.9.9"}' }
    throw new Error(`ENOENT: ${path}`)
  })
  on('session.model', () => ({ value: sessionModel }))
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

test('a background job is not started twice, and sleep is told to wait for it, until it ends', async ($, on) => {
  await engine(on, await aliasFor(DEEPSEEK_KEY))
  const started: string[] = []
  on('tool.call', (_, e) => {
    if (e.tool === 'Bash') started.push(e.command)
    return e.tool === 'Bash' && e.run_in_background ? { result: { backgroundTaskId: 'b42', stdout: '' } } : { result: {} }
  })
  on('prompt.submit', (_, e) => ({ text: e.text }) as never)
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
  await $.tool.call({ tool: 'Bash', command: './job.sh' })
  expect(started).toEqual(['./job.sh', 'cat out/report.txt', './job.sh'])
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
