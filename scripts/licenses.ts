// Collects the licenses of everything that gets into the program, for the "Legal" section.
// Run: bun scripts/licenses.ts
import { existsSync, readdirSync, readFileSync, realpathSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { $ } from 'bun'

const root = join(import.meta.dir, '..')
const out = join(root, 'apps/web/public')

interface Part {
  name: string
  license: string
  texts: string[]
}

/** Every license file in the folder of a package. */
function texts(folder: string): string[] {
  const files = readdirSync(folder).filter((name) => /^(licen[cs]e|copying|notice|unlicense)/i.test(name) && !/\.(js|ts|json)$/.test(name))
  return files
    .sort()
    .map((name) => join(folder, name))
    .filter((path) => Bun.file(path).size > 0 && !readdirSafe(path))
    .map((path) => readFileSync(path, 'utf8').replaceAll('\r', '').trim())
}

function readdirSafe(path: string): boolean {
  try {
    readdirSync(path)
    return true
  } catch {
    return false
  }
}

async function rust(): Promise<Part[]> {
  const data = await $`cargo metadata --format-version 1 --locked`.cwd(root).quiet().json()
  const packages = new Map<string, any>(data.packages.map((one: any) => [one.id, one]))
  const nodes = new Map<string, any>(data.resolve.nodes.map((node: any) => [node.id, node]))
  const queue = data.packages.filter((one: any) => ['recall-server', 'recall-cli', 'recall-wasm'].includes(one.name)).map((one: any) => one.id)
  const seen = new Set<string>(queue)
  for (const id of queue)
    for (const dep of nodes.get(id).deps)
      if (dep.dep_kinds.some((kind: any) => kind.kind === null) && !seen.has(dep.pkg)) {
        seen.add(dep.pkg)
        queue.push(dep.pkg)
      }
  return [...seen]
    .map((id) => packages.get(id))
    .filter((one) => one.source)
    .map((one) => ({
      name: `${one.name} ${one.version}`,
      license: one.license ?? 'see the text',
      texts: texts(dirname(one.manifest_path)),
    }))
}

function npm(): Part[] {
  const found = new Map<string, Part>()
  const visit = (folder: string) => {
    const info = JSON.parse(readFileSync(join(folder, 'package.json'), 'utf8'))
    const name = `${info.name} ${info.version}`
    if (found.has(name)) return
    found.set(name, { name, license: info.license ?? 'see the text', texts: info.private ? [] : texts(folder) })
    for (const dep of Object.keys(info.dependencies ?? {})) {
      let at = folder
      while (!existsSync(join(at, 'node_modules', dep, 'package.json')) && at !== dirname(at)) at = dirname(at)
      if (at !== dirname(at)) visit(realpathSync(join(at, 'node_modules', dep)))
      else console.warn(`${dep} was not found`)
    }
  }
  visit(join(root, 'apps/web'))
  // Gets into the bundle, though it is a tool for the build.
  visit(realpathSync(join(root, 'apps/web/node_modules/svelte')))
  return [...found.values()].filter((part) => !/^(recall-web|@recall\/)/.test(part.name))
}

const palettes = `Color themes use these palettes, with some colors made darker or lighter to be readable:
  Ayu, MIT, https://github.com/ayu-theme
  Catppuccin, MIT, https://github.com/catppuccin
  Gruvbox, MIT, https://github.com/morhetz/gruvbox
  Nord, MIT, https://github.com/nordtheme/nord
  Rosé Pine, MIT, https://github.com/rose-pine`

// Built into the PDF export.
const fonts: Part[] = ['Inter', 'JetBrainsMono'].map((name) => ({
  name: `${name} (font)`,
  license: 'OFL-1.1',
  texts: [readFileSync(join(root, `crates/pdf/fonts/LICENSE-${name}.txt`), 'utf8').replaceAll('\r', '').trim()],
}))

const parts = [...(await rust()), ...npm(), ...fonts].sort((a, b) => a.name.localeCompare(b.name, 'en'))
// The same license often differs only in line breaks.
const byText = Map.groupBy(
  parts.flatMap((part) => part.texts.map((text) => ({ name: part.name, text }))),
  ({ text }) => text.replace(/\s+/g, ' '),
)
const line = '-'.repeat(80)
const result = [
  'Recall is built with the work of these people. Thank you.',
  palettes,
  ['Packages and their licenses:', ...parts.map((part) => `  ${part.name}, ${part.license}`)].join('\n'),
  ...[...byText].map(([, same]) => `${line}\n${[...new Set(same.map((part) => part.name))].join(', ')}\n${line}\n\n${same[0]!.text}`),
].join('\n\n')

// The mark at the start tells browsers that it is UTF-8.
await Bun.write(join(out, 'third-party.txt'), `\ufeff${result}\n`)
await Bun.write(join(out, 'license.txt'), Bun.file(join(root, 'LICENSE')))
const silent = parts.filter((part) => !part.texts.length)
console.log(`${parts.length} packages; without a license file: ${silent.map((part) => `${part.name} (${part.license})`).join(', ') || 'none'}`)
