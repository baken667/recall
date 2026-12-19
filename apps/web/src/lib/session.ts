import { Page } from '../wasm/recall_wasm'
import { ApiError, type Content } from './api'

export type Status = 'saved' | 'saving' | 'failed'

interface Screen {
  /** The text with everything typed so far. */
  read: () => string
  /** False while the text must not be touched, such as in the middle of composing a character. */
  ready: () => boolean
  show: (text: string) => void
  onStatus: (status: Status) => void
}

const DELAY = 800
const RETRY = 5000

/** Keeps an open page in step with the server. Requests go strictly one after another. */
export class Session {
  private queue: Promise<unknown> = Promise.resolve()
  private timer: ReturnType<typeof setTimeout> | undefined
  private changed = false
  private screen: Screen | null = null

  private constructor(
    private content: Content,
    private id: string,
    private doc: Page,
    /** The server's version the document includes. */
    private seen: string,
  ) {}

  static async open(content: Content, id: string, version: string): Promise<Session> {
    return new Session(content, id, new Page(await content.document(id)), version)
  }

  get text(): string {
    return this.doc.body()
  }

  attach(screen: Screen) {
    this.screen = screen
  }

  get unsaved(): boolean {
    return this.changed || this.doc.is_dirty()
  }

  change() {
    this.changed = true
    this.screen?.onStatus('saving')
    this.schedule(DELAY)
  }

  private schedule(delay: number) {
    clearTimeout(this.timer)
    this.timer = setTimeout(() => void this.save(), delay)
  }

  private collect() {
    if (!this.changed || !this.screen) return
    this.doc.set_body(this.screen.read())
    this.changed = false
  }

  save(): Promise<void> {
    clearTimeout(this.timer)
    this.collect()
    return this.enqueue(async () => {
      const update = this.doc.take()
      if (update) {
        try {
          await this.content.update(this.id, update)
        } catch (e) {
          this.screen?.onStatus('failed')
          // Access was taken away or the page was deleted: repeating will not help.
          const final = e instanceof ApiError && [401, 403, 404].includes(e.status)
          if (!final) this.schedule(RETRY)
          throw e
        }
        this.doc.confirm()
      }
      if (!this.unsaved) this.screen?.onStatus('saved')
    })
  }

  /** Brings in what others and the AI wrote. */
  refresh(version: string): Promise<void> {
    if (version === this.seen) return Promise.resolve()
    return this.enqueue(async () => {
      const theirs = await this.content.document(this.id)
      if (!this.screen?.ready()) return
      this.collect()
      const before = this.doc.body()
      this.doc.merge(theirs)
      this.seen = version
      if (this.doc.body() !== before) this.screen.show(this.doc.body())
      if (this.doc.is_dirty()) this.schedule(DELAY)
    })
  }

  private enqueue(work: () => Promise<void>): Promise<void> {
    const result = this.queue.then(work)
    this.queue = result.catch(() => {})
    return result.catch(() => {})
  }

  /** Saves what is left. The page may already be off the screen. */
  async close() {
    const left = this.save()
    this.screen = null
    await left
    if (!this.doc.is_dirty()) clearTimeout(this.timer)
  }
}
