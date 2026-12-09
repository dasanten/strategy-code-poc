/** The server's message on which city the Player watches (`ServerMessage`). */
interface Watching {
  cityId: string | null
  ended?: string
  reason?: string
}

/** A city view the server ended by itself, or refused, and why. */
export interface WatchEnded {
  cityId: string
  reason: string
}

/**
 * The city this tab has told the server it is in the view of (`CONTEXT.md`: Watching). It stays
 * the same when the server ends the watching: the view then ends and says so with `watch`, so the
 * server always hears of it.
 */
export class CityWatch {
  readonly #send: (cityId: string | null) => void
  #cityId: string | undefined

  constructor(send: (cityId: string | null) => void) {
    this.#send = send
  }

  /** Watches a city, or none. */
  watch(cityId: string | undefined): void {
    if (this.#cityId === cityId) return
    this.#cityId = cityId
    this.#send(cityId ?? null)
  }

  /** Tells the server again, on a new socket. */
  again(): void {
    if (this.#cityId !== undefined) this.#send(this.#cityId)
  }

  /**
   * What the server's message ends of the view the Player is in now; nothing when it is about a
   * city they have left since.
   */
  endedBy({ ended, reason }: Watching): WatchEnded | undefined {
    if (ended === undefined || reason === undefined || ended !== this.#cityId) return undefined
    return { cityId: ended, reason }
  }
}
