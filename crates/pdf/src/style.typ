// The look of exported pages. The text comes after it, see `lib.rs`.
#let ink = rgb("#1d1d1f")
#let faded = rgb("#6f6f71")
#let line-color = rgb("#dcdce0")
#let shelf = rgb("#f5f5f7")
#let accent = rgb("#0062cc")
#let mono = ("JetBrains Mono", "Inter")

#set page(
  paper: "a4",
  margin: (x: 22mm, top: 20mm, bottom: 22mm),
  footer: context if counter(page).final().first() > 1 {
    set text(size: 8.5pt, fill: faded)
    align(center, counter(page).display("1 / 1", both: true))
  },
)
#set text(font: "Inter", size: 10.5pt, fill: ink, overhang: false)
#set par(leading: 0.72em, spacing: 1.05em)
#set block(spacing: 1.05em)
#set list(indent: 0.35em, body-indent: 0.6em, marker: text(fill: faded, "•"))
#set enum(indent: 0.35em, body-indent: 0.6em)
#set line(stroke: 0.6pt + line-color)

#show heading: set text(weight: 600)
#show heading: set block(above: 1.7em, below: 0.85em, sticky: true)
#show heading.where(level: 1): set text(size: 1.18em)
#show heading.where(level: 2): set text(size: 1.12em)
#show heading.where(level: 3): set text(size: 1.02em)
#show strong: set text(weight: 600)
#show raw: set text(font: mono, size: 1.08em, features: (calt: 0))
#show raw.where(block: false): highlight.with(fill: shelf, extent: 1.5pt, radius: 2pt)
#show raw.where(block: true): block.with(fill: shelf, inset: 10pt, radius: 4pt, width: 100%)
#show link: set text(fill: accent)

#let name(body) = block(below: 1.6em, text(size: 21pt, weight: 600, tracking: -0.015em, body))
#let quoted(body) = block(
  inset: (left: 11pt, y: 1pt),
  stroke: (left: 2pt + line-color),
  body,
)
#let rule = block(above: 1.8em, below: 1.8em, line(length: 100%))
#let picture(width, body, caption) = box(width: width, {
  body
  if caption != none { block(above: 5pt, below: 3pt, text(size: 0.85em, fill: faded, caption)) }
})
#let check(done) = box(
  width: 0.85em,
  height: 0.85em,
  radius: 2pt,
  baseline: 0.1em,
  fill: if done { accent },
  stroke: 0.7pt + if done { accent } else { faded },
  if done {
    place(curve(
      stroke: (paint: white, thickness: 1.1pt, cap: "round", join: "round"),
      curve.move((0.18em, 0.44em)),
      curve.line((0.36em, 0.62em)),
      curve.line((0.67em, 0.24em)),
    ))
  },
)
#let tasks(..items) = grid(
  columns: (auto, 1fr),
  column-gutter: 0.6em,
  row-gutter: 0.75em,
  ..items.pos().map(((mark, body)) => (
    if mark == none { text(fill: faded, "•") } else { check(mark) },
    if mark == true { text(fill: faded, body) } else { body },
  )).flatten()
)
#let sheet(columns, align, header, ..cells) = {
  set text(size: 0.94em)
  table(
    columns: columns,
    align: align,
    inset: (x: 7pt, y: 6pt),
    stroke: 0.6pt + line-color,
    fill: (_, y) => if y == 0 { shelf },
    table.header(..header.map(strong)),
    ..cells,
  )
}
