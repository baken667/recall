<!-- All pages of the project as dots, and links between them as lines. -->
<script lang="ts">
  import { Button, Icon, IconButton, Input, Menu, MenuItem } from '@recall/ui'
  import { forceCollide, forceLink, forceManyBody, forceSimulation, forceX, forceY, type Simulation } from 'd3-force'
  import { onMount, untrack } from 'svelte'
  import type { Arrow } from '../lib/api'
  import { app } from '../lib/app.svelte'
  import { graphOf, radius, type Dot, type Line } from '../lib/graph'
  import { t } from '../lib/i18n.svelte'
  import { settings } from '../lib/settings.svelte'

  /** Set to see only what is around one page. */
  let { around }: { around?: string } = $props()

  const COLORS = ['ink', 'faded', 'paper', 'accent', 'link'] as const
  const STEPS = 2
  /** A press that moved less is a click. */
  const CLICK = 5

  let canvas = $state<HTMLCanvasElement>()
  let arrows = $state.raw<Arrow[] | null>(null)
  let query = $state('')
  let hovered = $state.raw<Dot | null>(null)
  let size = $state({ width: 0, height: 0 })
  let dots = $state.raw<Dot[]>([])
  let lines: Line[] = []
  let simulation: Simulation<Dot, Line> | null = null
  /** Where the middle of the window looks, and how close. */
  let eye = { x: 0, y: 0, scale: 1 }
  let frame = 0
  const colors = {} as Record<(typeof COLORS)[number], string>
  const swatches: HTMLElement[] = $state([])
  const calm = matchMedia('(prefers-reduced-motion: reduce)')

  const center = $derived(around ? app.pages.find((page) => page.id === around) : undefined)
  const words = $derived(query.trim().toLowerCase())

  async function load() {
    try {
      const content = app.content
      const found = await content.links()
      if (content === app.content) arrows = found
    } catch (e) {
      app.fail(e)
      arrows ??= []
    }
  }

  onMount(() => {
    void load()
    // Another tab or the AI could add links meanwhile.
    const refresh = () => void Promise.all([app.refresh().catch(() => {}), load()])
    addEventListener('focus', refresh)
    const dark = matchMedia('(prefers-color-scheme: dark)')
    dark.addEventListener('change', draw)
    const observer = new ResizeObserver(([entry]) => {
      size = { width: entry!.contentRect.width, height: entry!.contentRect.height }
    })
    observer.observe(canvas!)
    const wheel = (event: WheelEvent) => {
      event.preventDefault()
      // A pinch on a touchpad comes as a wheel with ctrl. Lines and pages are not pixels.
      const unit = event.deltaMode ? 24 : 1
      zoom(Math.exp(-event.deltaY * unit * (event.ctrlKey ? 0.01 : 0.0018)), event.offsetX, event.offsetY)
    }
    // Svelte makes wheel listeners passive, and then the browser would zoom the page too.
    canvas!.addEventListener('wheel', wheel, { passive: false })
    return () => {
      removeEventListener('focus', refresh)
      dark.removeEventListener('change', draw)
      observer.disconnect()
      simulation?.stop()
      cancelAnimationFrame(frame)
    }
  })

  // The graph itself.
  $effect(() => {
    if (!arrows) return
    const { graphAlone: alone, graphMissing: missing, graphTags: tags } = settings.value
    const wanted = { alone, missing, tags, around: around ? { id: around, steps: STEPS } : null }
    const graph = graphOf(app.pages, arrows, wanted, untrack(() => dots))
    const fresh = graph.dots.some((dot) => dot.x === undefined)
    const first = !simulation
    // Reading `dots` here would start this effect over and over.
    dots = graph.dots
    lines = graph.lines
    simulation?.stop()
    simulation = forceSimulation<Dot, Line>(graph.dots)
      .force('links', forceLink<Dot, Line>(lines).distance(70).strength(0.5))
      .force('apart', forceManyBody<Dot>().strength(-190).distanceMax(600))
      .force('x', forceX<Dot>().strength(0.06))
      .force('y', forceY<Dot>().strength(0.06))
      .force('room', forceCollide<Dot>((dot) => radius(dot) + 5))
      .on('tick', draw)
      .stop()
    if (first || fresh || around) {
      // Arranged before it is seen: a graph that flies apart on every opening only distracts.
      simulation.tick(graph.dots.length > 1500 ? 60 : 250)
      untrack(fit)
    }
    if (first || calm.matches) draw()
    else simulation.alpha(0.3).restart()
  })

  $effect(() => {
    // Everything a picture depends on besides positions.
    void [size, hovered, words, settings.value.theme, settings.value.mode]
    draw()
  })

  let fitted = false
  function fit() {
    const { width, height } = size
    if (!width || !dots.length) return
    const xs = dots.map((dot) => dot.x!)
    const ys = dots.map((dot) => dot.y!)
    const [left, right, top, bottom] = [Math.min(...xs), Math.max(...xs), Math.min(...ys), Math.max(...ys)]
    const scale = Math.min((width - 140) / (right - left + 1), (height - 190) / (bottom - top + 1), 1.7)
    eye = { x: (left + right) / 2, y: (top + bottom) / 2, scale: Math.max(scale, 0.08) }
    fitted = true
    draw()
  }
  // The size of the window may become known after the graph.
  $effect(() => {
    if (size.width && dots.length && !fitted) fit()
  })

  const toScreen = (x: number, y: number) => [
    (x - eye.x) * eye.scale + size.width / 2,
    (y - eye.y) * eye.scale + size.height / 2,
  ] as const
  const toGraph = (x: number, y: number) => [
    (x - size.width / 2) / eye.scale + eye.x,
    (y - size.height / 2) / eye.scale + eye.y,
  ] as const

  function zoom(by: number, x = size.width / 2, y = size.height / 2) {
    const [gx, gy] = toGraph(x, y)
    const scale = Math.min(6, Math.max(0.05, eye.scale * by))
    eye = { scale, x: gx - (x - size.width / 2) / scale, y: gy - (y - size.height / 2) / scale }
    draw()
  }

  function draw() {
    cancelAnimationFrame(frame)
    frame = requestAnimationFrame(paint)
  }

  function paint() {
    const context = canvas?.getContext('2d')
    if (!canvas || !context || !size.width) return
    const ratio = devicePixelRatio
    const [width, height] = [Math.round(size.width * ratio), Math.round(size.height * ratio)]
    if (canvas.width !== width || canvas.height !== height) Object.assign(canvas, { width, height })
    COLORS.forEach((name, i) => (colors[name] = getComputedStyle(swatches[i]!).color))
    context.setTransform(ratio, 0, 0, ratio, 0, 0)
    context.clearRect(0, 0, size.width, size.height)

    const near = new Set<Dot>()
    if (hovered) {
      near.add(hovered)
      for (const { source, target } of lines) {
        if (source === hovered) near.add(target)
        if (target === hovered) near.add(source)
      }
    }
    const bright = (dot: Dot) => (hovered ? near.has(dot) : !words || dot.title.toLowerCase().includes(words))
    const zoomed = Math.sqrt(eye.scale)

    for (const line of lines) {
      const own = hovered !== null && (line.source === hovered || line.target === hovered)
      const [x1, y1] = toScreen(line.source.x!, line.source.y!)
      const [x2, y2] = toScreen(line.target.x!, line.target.y!)
      context.globalAlpha = own ? 1 : hovered || words ? 0.15 : 0.45
      context.strokeStyle = context.fillStyle = own ? colors.accent : colors.faded
      context.lineWidth = own ? 1.5 : 1
      context.beginPath()
      context.moveTo(x1, y1)
      context.lineTo(x2, y2)
      context.stroke()
      if (!own) continue
      // Where the link leads matters only for the page under the pointer.
      const turn = Math.atan2(y2 - y1, x2 - x1)
      const gap = radius(line.target) * zoomed + 2
      const [tipX, tipY] = [x2 - Math.cos(turn) * gap, y2 - Math.sin(turn) * gap]
      context.beginPath()
      context.moveTo(tipX, tipY)
      for (const side of [-0.45, 0.45]) context.lineTo(tipX - 8 * Math.cos(turn + side), tipY - 8 * Math.sin(turn + side))
      context.fill()
    }

    context.lineWidth = 1.5
    for (const dot of dots) {
      const [x, y] = toScreen(dot.x!, dot.y!)
      context.globalAlpha = bright(dot) ? 1 : 0.2
      context.beginPath()
      context.arc(x, y, Math.max(1.5, radius(dot) * zoomed), 0, 7)
      context.fillStyle = dot.missing ? colors.paper : dot === hovered || dot.id === around || (words && bright(dot)) ? colors.accent : dot.tag ? colors.link : colors.faded
      context.fill()
      if (dot.missing) {
        context.strokeStyle = colors.faded
        context.stroke()
      }
    }

    const family = getComputedStyle(canvas).fontFamily
    context.textAlign = 'center'
    context.lineJoin = 'round'
    const label = (text: string, x: number, y: number, color: string) => {
      context.strokeStyle = colors.paper
      context.lineWidth = 3
      context.strokeText(text, x, y)
      context.fillStyle = color
      context.fillText(text, x, y)
    }
    const short = (text: string) => (text.length > 40 ? `${text.slice(0, 39)}…` : text)
    context.font = `12px ${family}`
    for (const dot of dots) {
      const chosen = dot === hovered || near.has(dot) || dot.id === around || (words !== '' && bright(dot))
      // Names of important pages are seen from afar, the rest appear closer.
      const alpha = chosen ? 1 : Math.min(1, Math.max(0, (eye.scale * (1 + dot.links * 0.12) - 0.55) * 2.5))
      if (alpha < 0.05) continue
      const [x, y] = toScreen(dot.x!, dot.y!)
      if (x < -100 || y < -30 || x > size.width + 100 || y > size.height + 30) continue
      context.globalAlpha = bright(dot) ? alpha : alpha * 0.2
      label(short(dot.title), x, y + radius(dot) * zoomed + 14, dot.missing ? colors.faded : colors.ink)
    }
    context.font = `11px ${family}`
    context.globalAlpha = 1
    for (const { source, target, relation } of lines)
      if (relation && (source === hovered || target === hovered)) {
        const [x, y] = toScreen((source.x! + target.x!) / 2, (source.y! + target.y!) / 2)
        label(short(relation), x, y + 4, colors.accent)
      }
  }

  function dotAt(event: PointerEvent): Dot | null {
    const [x, y] = toGraph(event.offsetX, event.offsetY)
    const reach = (event.pointerType === 'mouse' ? 5 : 14) / eye.scale
    const found = simulation?.find(x, y, 40 / eye.scale + reach)
    if (!found) return null
    const size = (radius(found) * Math.sqrt(eye.scale)) / eye.scale
    return Math.hypot(found.x! - x, found.y! - y) <= size + reach ? found : null
  }

  let held: Dot | null = null
  let moved = 0
  const fingers = new Map<number, { x: number; y: number }>()
  const spread = () => {
    const [a, b] = [...fingers.values()]
    return Math.hypot(a!.x - b!.x, a!.y - b!.y)
  }

  function press(event: PointerEvent) {
    if (event.button) return
    canvas!.setPointerCapture(event.pointerId)
    fingers.set(event.pointerId, { x: event.offsetX, y: event.offsetY })
    if (fingers.size === 1) moved = 0
    held = fingers.size === 1 ? dotAt(event) : null
  }

  function move(event: PointerEvent) {
    const finger = fingers.get(event.pointerId)
    if (!finger) {
      hovered = dotAt(event)
      return
    }
    const [dx, dy] = [event.offsetX - finger.x, event.offsetY - finger.y]
    moved += Math.abs(dx) + Math.abs(dy)
    const before = fingers.size === 2 ? spread() : 0
    Object.assign(finger, { x: event.offsetX, y: event.offsetY })
    if (moved < CLICK) return
    if (fingers.size === 2) {
      const [a, b] = [...fingers.values()]
      zoom(spread() / before, (a!.x + b!.x) / 2, (a!.y + b!.y) / 2)
    } else if (held) {
      ;[held.fx, held.fy] = toGraph(event.offsetX, event.offsetY)
      ;[held.x, held.y] = [held.fx, held.fy]
      if (calm.matches) draw()
      else simulation?.alphaTarget(0.25).restart()
    } else {
      eye = { ...eye, x: eye.x - dx / eye.scale, y: eye.y - dy / eye.scale }
      draw()
    }
  }

  function release(event: PointerEvent) {
    if (!fingers.delete(event.pointerId)) return
    simulation?.alphaTarget(0)
    const dot = held
    held = null
    if (!dot) return
    dot.fx = dot.fy = null
    if (event.type === 'pointerup' && moved < CLICK) void open(dot)
  }

  async function open(dot: Dot) {
    if (dot.tag) app.openTag(dot.title.slice(1))
    else if (!dot.missing) app.openPage(dot.id)
    else if (app.canManage) {
      const page = await app.create(dot.title)
      if (page) app.openPage(page.id)
    }
  }

  /** Enter in the field opens the page when it is the only one found. */
  function openFound(event: SubmitEvent) {
    event.preventDefault()
    const found = words ? dots.filter((dot) => dot.title.toLowerCase().includes(words)) : []
    const exact = found.find((dot) => dot.title.toLowerCase() === words) ?? (found.length === 1 ? found[0] : null)
    if (exact) void open(exact)
  }
</script>

<main class="relative h-full min-h-80 overflow-hidden">
  <h1 class="sr-only">{t('graph')}</h1>
  <canvas
    bind:this={canvas}
    class={['absolute inset-0 size-full touch-none select-none', hovered ? 'cursor-pointer' : 'cursor-grab active:cursor-grabbing']}
    aria-label={t('graphLabel', { pages: dots.length })}
    onpointerdown={press}
    onpointermove={move}
    onpointerup={release}
    onpointercancel={release}
    onpointerleave={() => (hovered = null)}
  ></canvas>
  {#each COLORS as name, i (name)}<i bind:this={swatches[i]} hidden style="color: var(--{name})"></i>{/each}

  <div class="pointer-events-none absolute inset-x-0 top-0 flex h-13 items-center gap-1 pr-2.5 transition-[padding] duration-250 ease-soft *:pointer-events-auto motion-reduce:transition-none max-md:pl-13 {settings.value.sidebar ? 'md:pl-3' : 'md:pl-13'}">
    <form class="w-full max-w-56" onsubmit={openFound}>
      <Input label={t('graphFind')} type="search" bind:value={query} class="w-full" />
    </form>
    {#if around}
      <Button variant="soft" onclick={() => app.openGraph()}><span class="max-w-40 truncate">{center?.title ?? t('page')}</span><Icon name="close" /><span class="sr-only">{t('graphAll')}</span></Button>
    {/if}
    <div class="flex-1"></div>
    <Menu label={t('graphShow')} class="control-square justify-center px-0! text-faded">
      {#snippet trigger()}<Icon name="sliders" />{/snippet}
      <MenuItem current={settings.value.graphAlone} onselect={() => settings.set({ graphAlone: !settings.value.graphAlone })}>{t('graphAlone')}</MenuItem>
      <MenuItem current={settings.value.graphMissing} onselect={() => settings.set({ graphMissing: !settings.value.graphMissing })}>{t('graphMissing')}</MenuItem>
      <MenuItem current={settings.value.graphTags} onselect={() => settings.set({ graphTags: !settings.value.graphTags })}>{t('tags')}</MenuItem>
    </Menu>
  </div>
  <div class="absolute bottom-2.5 right-2.5 flex gap-0.5 text-faded">
    <IconButton icon="divider" label={t('zoomOut')} onclick={() => zoom(1 / 1.4)} />
    <IconButton icon="plus" label={t('zoomIn')} onclick={() => zoom(1.4)} />
    <IconButton icon="fit" label={t('zoomFit')} onclick={fit} />
  </div>

  {#if arrows && !dots.length}
    <div class="pointer-events-none absolute inset-0 grid place-content-center px-8 text-center">
      <p class="font-medium">{t('graphEmpty')}</p>
      <p class="mt-1 max-w-80 text-pretty text-faded">{t('graphEmptyHint')}</p>
    </div>
  {/if}
</main>
