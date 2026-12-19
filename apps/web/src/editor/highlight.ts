// Finds colors for code. Loaded only for pages that have code in a known language.
import bash from 'highlight.js/lib/languages/bash'
import c from 'highlight.js/lib/languages/c'
import cpp from 'highlight.js/lib/languages/cpp'
import csharp from 'highlight.js/lib/languages/csharp'
import css from 'highlight.js/lib/languages/css'
import dart from 'highlight.js/lib/languages/dart'
import diff from 'highlight.js/lib/languages/diff'
import dockerfile from 'highlight.js/lib/languages/dockerfile'
import elixir from 'highlight.js/lib/languages/elixir'
import go from 'highlight.js/lib/languages/go'
import graphql from 'highlight.js/lib/languages/graphql'
import ini from 'highlight.js/lib/languages/ini'
import java from 'highlight.js/lib/languages/java'
import javascript from 'highlight.js/lib/languages/javascript'
import json from 'highlight.js/lib/languages/json'
import kotlin from 'highlight.js/lib/languages/kotlin'
import lua from 'highlight.js/lib/languages/lua'
import makefile from 'highlight.js/lib/languages/makefile'
import markdown from 'highlight.js/lib/languages/markdown'
import nginx from 'highlight.js/lib/languages/nginx'
import php from 'highlight.js/lib/languages/php'
import powershell from 'highlight.js/lib/languages/powershell'
import python from 'highlight.js/lib/languages/python'
import r from 'highlight.js/lib/languages/r'
import ruby from 'highlight.js/lib/languages/ruby'
import rust from 'highlight.js/lib/languages/rust'
import scss from 'highlight.js/lib/languages/scss'
import sql from 'highlight.js/lib/languages/sql'
import swift from 'highlight.js/lib/languages/swift'
import typescript from 'highlight.js/lib/languages/typescript'
import xml from 'highlight.js/lib/languages/xml'
import yaml from 'highlight.js/lib/languages/yaml'
import { createLowlight } from 'lowlight'

// `html` and `toml` are other names of these grammars.
export const lowlight = createLowlight({
  ...{ bash, c, cpp, csharp, css, dart, diff, dockerfile, elixir, go, graphql, ini, java, javascript, json, kotlin },
  ...{ lua, makefile, markdown, nginx, php, powershell, python, r, ruby, rust, scss, sql, swift, typescript, xml, yaml },
})

export interface Span {
  from: number
  to: number
  kind: string
}

const KINDS: Record<string, string[]> = {
  keyword: ['keyword', 'name', 'selector-tag', 'selector-pseudo', 'doctag'],
  string: ['string', 'regexp', 'addition', 'link', 'code'],
  number: ['number', 'literal', 'symbol', 'bullet', 'variable', 'template-variable'],
  title: ['title', 'type', 'built_in', 'attr', 'attribute', 'property', 'section', 'selector-class', 'selector-id', 'selector-attr'],
  comment: ['comment', 'quote', 'meta'],
  deletion: ['deletion'],
  // Code inside of a string.
  plain: ['subst'],
}
const kindOf = new Map(Object.entries(KINDS).flatMap(([kind, names]) => names.map((name) => [`hljs-${name}`, kind])))

type Tree = ReturnType<typeof lowlight.highlight>
type Part = Tree['children'][number]

/** Colored parts of the text, one after another. */
export function highlight(language: string, text: string): Span[] {
  const spans: Span[] = []
  let at = 0
  const visit = (part: Part, kind: string) => {
    if (part.type === 'text') {
      const from = at
      at += part.value.length
      if (kind !== 'plain') spans.push({ from, to: at, kind })
    } else if (part.type === 'element') {
      const names = part.properties.className as string[] | undefined
      const own = kindOf.get(names?.[0] ?? '') ?? kind
      for (const child of part.children) visit(child as Part, own)
    }
  }
  for (const part of lowlight.highlight(language, text).children) visit(part, 'plain')
  return spans
}
