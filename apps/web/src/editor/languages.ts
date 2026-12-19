// Languages to choose from. The grammars are in highlight.ts, which is loaded only when it is needed.
export const languages: Record<string, string> = {
  bash: 'Bash',
  c: 'C',
  csharp: 'C#',
  cpp: 'C++',
  css: 'CSS',
  dart: 'Dart',
  diff: 'Diff',
  dockerfile: 'Dockerfile',
  elixir: 'Elixir',
  go: 'Go',
  graphql: 'GraphQL',
  html: 'HTML',
  ini: 'INI',
  java: 'Java',
  javascript: 'JavaScript',
  json: 'JSON',
  kotlin: 'Kotlin',
  lua: 'Lua',
  makefile: 'Makefile',
  markdown: 'Markdown',
  nginx: 'Nginx',
  php: 'PHP',
  powershell: 'PowerShell',
  python: 'Python',
  r: 'R',
  ruby: 'Ruby',
  rust: 'Rust',
  scss: 'SCSS',
  sql: 'SQL',
  swift: 'Swift',
  toml: 'TOML',
  typescript: 'TypeScript',
  xml: 'XML',
  yaml: 'YAML',
}

/** Other names people write after ```. */
const same: Record<string, string> = {
  sh: 'bash',
  shell: 'bash',
  zsh: 'bash',
  fish: 'bash',
  console: 'bash',
  h: 'c',
  cs: 'csharp',
  'c#': 'csharp',
  'c++': 'cpp',
  cc: 'cpp',
  hpp: 'cpp',
  patch: 'diff',
  docker: 'dockerfile',
  ex: 'elixir',
  golang: 'go',
  gql: 'graphql',
  htm: 'html',
  svelte: 'html',
  vue: 'html',
  conf: 'ini',
  env: 'ini',
  js: 'javascript',
  jsx: 'javascript',
  mjs: 'javascript',
  json5: 'json',
  jsonc: 'json',
  kt: 'kotlin',
  make: 'makefile',
  md: 'markdown',
  ps1: 'powershell',
  pwsh: 'powershell',
  py: 'python',
  rb: 'ruby',
  rs: 'rust',
  postgresql: 'sql',
  ts: 'typescript',
  tsx: 'typescript',
  svg: 'xml',
  yml: 'yaml',
}

/** The first word after ```; the rest is for other programs. */
export const written = (params: string): string => /^\S*/.exec(params.trim())![0]

export function languageOf(params: string): string | null {
  const name = written(params).toLowerCase()
  const id = same[name] ?? name
  return Object.hasOwn(languages, id) ? id : null
}

/** Changes only the language and keeps what follows it. */
export const withLanguage = (params: string, language: string): string =>
  language ? (language + params.trim().slice(written(params).length)).trim() : ''
