import { useCallback, useEffect, useRef, useState } from 'react'
import { PROTOCOL_VERSION, WS_PATH } from '@csp/shared-types'
import { inArrivalOrder, onClose } from './socket-frames.js'
import type {
  SeenBuilding,
  Army,
  SeenCarriage,
  SeenCity,
  Diplomacy,
  FirstDay,
  FirstHour,
  SeenHorse,
  MapInfo,
  OrderRequest,
  Pile,
  RealmEvent,
  SeenResident,
  SeenCaravan,
  SeenTrader,
  SeenVessel,
  SeenMachine,
  SeenPatch,
  TraderVisit,
  SeenEntity,
  Remembered,
  ScriptLogLine,
  ScriptMemory,
  ScriptRunSeen,
  ServerMessage,
  VeinWord,
  DrifterCard,
  ResearchCard,
  OnTheWay,
  WorkplaceSettings,
  Waypoint,
} from '@csp/shared-types'
import { api } from './api.js'
import { appendEvents } from '../realm/realm-log.js'
import { applyRegionMap, type RegionState } from '../map/region.js'
import { decodeExploredCounts } from '../map/chunk-codec.js'
import { lastSeenByKind, type LastSeen } from '../building/last-seen.js'
import { CityWatch, type WatchEnded } from './city-watch.js'
import { feedMirror } from './world-mirror.js'
import { setOwnResearch, updateOwnResearch } from '../research/own-research.js'

/**
 * `throttled`: the server closed the socket for sending too much; it reconnects after a wait.
 * `updated`: the game was updated since the tab loaded; it does not reconnect, the Player reloads.
 */
export type ConnectionStatus = 'connecting' | 'open' | 'closed' | 'throttled' | 'updated'

/** How long the client waits to connect again after the server closed it for sending too much. */
const THROTTLED_RETRY_MS = 10_000

/** What the client knows of the world: the map, which chunks it may load and the entities in sight. */
export interface ClientWorld {
  tick: number
  map: MapInfo
  /** Chunks with explored terrain, loaded on demand from `TERRAIN_BATCH_PATH`. */
  exploredChunks: ReadonlySet<number>
  /** How many tiles of each explored chunk are explored: the browser keeps terrain by it (ADR 0034). */
  exploredCounts: ReadonlyMap<number, number>
  /** Chunks whose explored terrain grew in the latest tick; any copy loaded before is stale. */
  grownChunks: readonly number[]
  /** The Player's realm and home city, where the view starts. */
  home: Extract<ServerMessage, { type: 'welcome' }>['home']
  /** What the Player's residents see, by kind (`CONTEXT.md`: Sight). */
  residents: SeenResident[]
  cities: SeenCity[]
  buildings: SeenBuilding[]
  horses: SeenHorse[]
  carriages: SeenCarriage[]
  piles: Pile[]
  /** The Player's own armies (`CONTEXT.md`: Army). */
  armies: Army[]
  /** The Trade Org caravans in sight (`CONTEXT.md`: Caravan). */
  caravans: SeenCaravan[]
  /** The wandering traders in sight (`CONTEXT.md`: Wandering trader). */
  traders: SeenTrader[]
  /** Boats on the water in sight (`CONTEXT.md`: Vessels in sight). */
  vessels: SeenVessel[]
  /** Siege machines in sight (`CONTEXT.md`: Siege machine). */
  machines: SeenMachine[]
  /** The tiles in sight that aren't full for gathering (`CONTEXT.md`: Patch). */
  patches: SeenPatch[]
  /**
   * What the Player remembers out of their sight (`CONTEXT.md`: Last seen), kept apart from what
   * is in sight: never both at once.
   */
  lastSeen: LastSeen
  /** The Player's realm log, oldest first. */
  events: RealmEvent[]
  /** The Player's alliance, invitations and the realms they could invite. */
  diplomacy: Diplomacy
  /** The Region map over the Player's explored terrain; null until the server has one. */
  region: RegionState | null
  /** Whether the Player may still claim their Horse offer (`CONTEXT.md`: Horse offer). */
  horseOffer: boolean
  /** The tiles ("x,y") of the dry nodes the Player knows are gone (`CONTEXT.md`: Running dry). */
  goneNodes: ReadonlySet<string>
  /** Wandering traders standing at the realm's cities, in sight or not (`CONTEXT.md`: Trader stop). */
  traderVisits: TraderVisit[]
  /** The Player's Zeal, in game hours of rallying (`CONTEXT.md`: Zeal). */
  zeal: number
  /** The Player's waypoints, oldest first (`CONTEXT.md`: Waypoint). */
  waypoints: Waypoint[]
  /** The Player's first-day card (`CONTEXT.md`: First day). */
  firstDay: FirstDay
  /** The Player's first-hour card (`CONTEXT.md`: First hour). */
  firstHour: FirstHour
  /** The realm's Workplace settings (`CONTEXT.md`), by building id. */
  workSettings: Readonly<Record<string, WorkplaceSettings>>
  /**
   * How the veins of the workplaces the realm or an ally works stand, by building id (`CONTEXT.md`:
   * Running dry): words, never a number.
   */
  veins: Readonly<Record<string, VeinWord>>
  /** Whether drifters come to the city the Leader lives in (`CONTEXT.md`: Drifters on the city card). */
  drifters: DrifterCard | null
  /** The goods on their way to the realm's storages (`CONTEXT.md`: Goods in the top bar). */
  onTheWay: OnTheWay
  /** The realm's research (`docs/context/research.md`): what it knows, its progress, its Academies. */
  research: ResearchCard
}

/** Sorts what is in sight by kind, dropping the tag. */
export function byKind(entities: Iterable<SeenEntity>) {
  const out = {
    residents: [] as SeenResident[],
    cities: [] as SeenCity[],
    buildings: [] as SeenBuilding[],
    horses: [] as SeenHorse[],
    carriages: [] as SeenCarriage[],
    piles: [] as Pile[],
    armies: [] as Army[],
    caravans: [] as SeenCaravan[],
    traders: [] as SeenTrader[],
    vessels: [] as SeenVessel[],
    machines: [] as SeenMachine[],
    patches: [] as SeenPatch[],
  }
  for (const { is, ...e } of entities) {
    if (is === 'resident') out.residents.push(e as SeenResident)
    else if (is === 'city') out.cities.push(e as SeenCity)
    else if (is === 'building') out.buildings.push(e as SeenBuilding)
    else if (is === 'horse') out.horses.push(e as SeenHorse)
    else if (is === 'carriage') out.carriages.push(e as SeenCarriage)
    else if (is === 'army') out.armies.push(e as Army)
    else if (is === 'caravan') out.caravans.push(e as SeenCaravan)
    else if (is === 'trader') out.traders.push(e as SeenTrader)
    else if (is === 'vessel') out.vessels.push(e as SeenVessel)
    else if (is === 'machine') out.machines.push(e as SeenMachine)
    else if (is === 'patch') out.patches.push(e as SeenPatch)
    else out.piles.push(e as Pile)
  }
  return out
}

/** The tiles of dry nodes as the server lists them, as the keys the map looks them up by. */
function goneNodesOf(tiles: ReadonlyArray<readonly [number, number]>): ReadonlySet<string> {
  return new Set(tiles.map(([x, y]) => `${x},${y}`))
}

/** Tells the server which scripts the Player watches now (`watchScript`). */
function sendWatch(socket: WebSocket | null, watched: ReadonlyMap<string, number>) {
  if (socket?.readyState !== WebSocket.OPEN) return
  socket.send(JSON.stringify({ type: 'watch', ids: [...watched.keys()] }))
}

/** Tells the server which city's view the Player is in, or that it is none (`watchCity`). */
function sendWatchCity(socket: WebSocket | null, cityId: string | null) {
  if (socket?.readyState !== WebSocket.OPEN) return
  socket.send(JSON.stringify({ type: 'watchCity', cityId }))
}

/**
 * Keeps the client's copy of what the Player sees in sync with the server (ADR 0006): the
 * welcome message brings everything in sight, the Player's Last seen and the realm log, every
 * tick brings changes, ids that left sight, changes to Last seen and new realm events.
 * Calls `onLoggedOut` when the session is no longer valid.
 */
export function useWorld(onLoggedOut: () => void) {
  const [world, setWorld] = useState<ClientWorld | null>(null)
  // Set while the Player has no realm and is to name it: the Leader's name from the game.
  const [founding, setFounding] = useState<{ leaderName: string } | null>(null)
  const [status, setStatus] = useState<ConnectionStatus>('connecting')
  const socketRef = useRef<WebSocket | null>(null)
  const answers = useRef(new Map<string, (rejected: string | undefined) => void>())
  // The residents and armies whose Script tab is open, with how many cards show it, and the
  // memory the server last sent of each one's script and how it last ran (`CONTEXT.md`:
  // Debugging a script), and of each resident's script log (Script log).
  const watched = useRef(new Map<string, number>())
  const [memories, setMemories] = useState<ReadonlyMap<string, ScriptMemory | null>>(new Map())
  const [runs, setRuns] = useState<ReadonlyMap<string, ScriptRunSeen | null>>(new Map())
  // The city whose view this tab is in (`CONTEXT.md`: Watching), and the last time the server ended
  // that by itself, with why.
  const [cityWatch] = useState(() => new CityWatch((id) => sendWatchCity(socketRef.current, id)))
  const [watchEnded, setWatchEnded] = useState<WatchEnded>()
  const [scriptLogs, setScriptLogs] = useState<ReadonlyMap<string, ScriptLogLine[] | null>>(
    new Map(),
  )

  useEffect(() => {
    let socket: WebSocket | null = null
    let retry: ReturnType<typeof setTimeout> | undefined
    let stopped = false
    let entities = new Map<string, SeenEntity>()
    let remembered = new Map<string, Remembered>()

    const connect = () => {
      setStatus('connecting')
      const proto = location.protocol === 'https:' ? 'wss' : 'ws'
      const own = new WebSocket(`${proto}://${location.host}${WS_PATH}?v=${PROTOCOL_VERSION}`)
      socket = own
      socketRef.current = own
      own.binaryType = 'arraybuffer'
      own.onopen = () => setStatus('open')
      // Large messages come gzipped and take a while to unpack: applied in arrival order.
      const receive = inArrivalOrder((text) => {
        if (stopped || socket !== own) return
        const msg = JSON.parse(text) as ServerMessage
        // The rules module keeps its own copy of the world, from the same text (`world-mirror.ts`).
        feedMirror(msg.type, text)
        handle(msg)
      })
      own.onmessage = (ev: MessageEvent<string | ArrayBuffer>) => receive(ev.data)
      const handle = (msg: ServerMessage) => {
        if (msg.type === 'founding') {
          setWorld(null)
          setFounding({ leaderName: msg.leaderName })
        } else if (msg.type === 'welcome') {
          setFounding(null)
          // The founding request, if one was waiting, succeeded.
          for (const [id, answer] of answers.current) {
            if (id.startsWith('found-')) {
              answers.current.delete(id)
              answer(undefined)
            }
          }
          setOwnResearch(msg.home.realmId, msg.research)
          entities = new Map(msg.entities.map((e) => [e.id, e]))
          remembered = new Map(msg.lastSeen.map((e) => [e.id, e]))
          const exploredCounts = decodeExploredCounts(msg.exploredCounts ?? [])
          setWorld({
            map: msg.map,
            exploredCounts,
            exploredChunks: new Set(
              msg.exploredCounts ? exploredCounts.keys() : msg.exploredChunks,
            ),
            grownChunks: [],
            home: msg.home,
            tick: msg.tick,
            events: msg.events,
            diplomacy: msg.diplomacy,
            region: msg.region && applyRegionMap(null, msg.region, msg.map.size),
            horseOffer: msg.horseOffer,
            goneNodes: goneNodesOf(msg.goneNodes),
            traderVisits: msg.traderVisits,
            zeal: msg.zeal,
            waypoints: msg.waypoints,
            firstDay: msg.firstDay,
            firstHour: msg.firstHour,
            workSettings: msg.workSettings,
            veins: msg.veins,
            drifters: msg.drifters,
            onTheWay: msg.onTheWay,
            research: msg.research,
            ...byKind(entities.values()),
            lastSeen: lastSeenByKind(remembered.values()),
          })
          if (watched.current.size > 0) sendWatch(socket, watched.current)
          cityWatch.again()
        } else if (msg.type === 'watching') {
          const ended = cityWatch.endedBy(msg)
          if (ended) setWatchEnded(ended)
        } else if (msg.type === 'scriptMemory') {
          if (!watched.current.has(msg.id)) return
          setMemories((m) => new Map(m).set(msg.id, msg.memory))
        } else if (msg.type === 'scriptRun') {
          if (!watched.current.has(msg.id)) return
          setRuns((m) => new Map(m).set(msg.id, msg.run))
        } else if (msg.type === 'scriptLog') {
          if (!watched.current.has(msg.id)) return
          setScriptLogs((m) => new Map(m).set(msg.id, msg.lines))
        } else if (msg.type === 'firstDay') {
          setWorld((w) => w && { ...w, firstDay: msg.firstDay })
        } else if (msg.type === 'firstHour') {
          setWorld((w) => w && { ...w, firstHour: msg.firstHour })
        } else if (msg.type === 'ack' || msg.type === 'rejected') {
          const answer = answers.current.get(msg.requestId)
          answers.current.delete(msg.requestId)
          answer?.(msg.type === 'rejected' ? msg.reason : undefined)
        } else if (msg.type === 'tick') {
          updateOwnResearch(msg.research)
          for (const e of msg.changed) entities.set(e.id, e)
          for (const id of msg.gone) entities.delete(id)
          const changed = msg.changed.length > 0 || msg.gone.length > 0
          for (const e of msg.lastSeen?.changed ?? []) remembered.set(e.id, e)
          for (const id of msg.lastSeen?.gone ?? []) remembered.delete(id)
          setWorld((w) => {
            if (!w) return w
            const grown = msg.explored
            const exploredChunks =
              grown.length > 0 ? new Set([...w.exploredChunks, ...grown]) : w.exploredChunks
            const exploredCounts = msg.exploredCounts
              ? new Map([...w.exploredCounts, ...decodeExploredCounts(msg.exploredCounts)])
              : w.exploredCounts
            const seen = changed ? byKind(entities.values()) : {}
            const lastSeen = msg.lastSeen ? { lastSeen: lastSeenByKind(remembered.values()) } : {}
            const events = appendEvents(w.events, msg.events)
            const diplomacy = msg.diplomacy ?? w.diplomacy
            const region = msg.region ? applyRegionMap(w.region, msg.region, w.map.size) : w.region
            return {
              ...w,
              ...seen,
              ...lastSeen,
              home: {
                ...w.home,
                ...(msg.leaderId ? { leaderId: msg.leaderId } : {}),
                ...(msg.realmName ? { realmName: msg.realmName } : {}),
                // Null once the realm has no heir (`CONTEXT.md`: Heir).
                ...(msg.heirId !== undefined ? { heirId: msg.heirId } : {}),
              },
              tick: msg.tick,
              exploredChunks,
              exploredCounts,
              grownChunks: grown,
              events,
              diplomacy,
              region,
              horseOffer: msg.horseOffer ?? w.horseOffer,
              goneNodes: msg.goneNodes ? goneNodesOf(msg.goneNodes) : w.goneNodes,
              traderVisits: msg.traderVisits ?? w.traderVisits,
              zeal: msg.zeal ?? w.zeal,
              workSettings: msg.workSettings ?? w.workSettings,
              veins: msg.veins ?? w.veins,
              drifters: msg.drifters !== undefined ? msg.drifters : w.drifters,
              onTheWay: msg.onTheWay ?? w.onTheWay,
              research: msg.research ?? w.research,
              waypoints: msg.waypoints ?? w.waypoints,
            }
          })
        }
      }
      own.onclose = (ev) => {
        if (stopped) return setStatus('closed')
        const then = onClose(ev.code)
        // The game was updated since this tab loaded: the Player reloads, it does not reconnect.
        if (then === 'updated') return setStatus('updated')
        // A creative server restored a checkpoint: the whole world changed, so load it afresh.
        if (then === 'reload') return location.reload()
        // The server closed it for sending too much: wait before trying again.
        if (then === 'throttled') {
          setStatus('throttled')
          retry = setTimeout(connect, THROTTLED_RETRY_MS)
          return
        }
        setStatus('closed')
        // The server ended the session (logged out elsewhere, a password reset, or it expired):
        // the login screen, not a reconnect.
        if (then === 'loggedOut') return onLoggedOut()
        // A refused socket looks like any other close; ask the API whether we're still logged in.
        api.me().then(
          () => {
            if (!stopped) retry = setTimeout(connect, 2000)
          },
          (err: { code?: string }) => {
            if (err.code === 'not-logged-in') onLoggedOut()
            else if (!stopped) retry = setTimeout(connect, 2000)
          },
        )
      }
    }
    connect()

    return () => {
      stopped = true
      clearTimeout(retry)
      socket?.close()
    }
  }, [onLoggedOut])

  /**
   * Watches the script memory of a resident or army while its Script tab is open (`memories`),
   * and a resident's script log (`scriptLogs`); the function it returns stops watching it.
   */
  const watchScript = useCallback((id: string) => {
    const count = watched.current.get(id) ?? 0
    watched.current.set(id, count + 1)
    if (count === 0) sendWatch(socketRef.current, watched.current)
    return () => {
      const left = (watched.current.get(id) ?? 1) - 1
      if (left > 0) return void watched.current.set(id, left)
      watched.current.delete(id)
      sendWatch(socketRef.current, watched.current)
      const without = <T>(m: ReadonlyMap<string, T>) => {
        const next = new Map(m)
        next.delete(id)
        return next
      }
      setMemories(without)
      setRuns(without)
      setScriptLogs(without)
    }
  }, [])

  /**
   * Watches a city while the Player is in its view (`CONTEXT.md`: Watching), also after the socket
   * connects again, or none. `watchEnded` says when the server ended it and why.
   */
  const watchCity = useCallback((cityId: string | undefined) => {
    cityWatch.watch(cityId)
  }, [])

  /**
   * Sends an order (ADR 0002). Resolves with the server's reason when it is rejected, or
   * undefined once it is accepted; it takes effect from the next tick.
   */
  const sendOrder = useCallback((order: OrderRequest): Promise<string | undefined> => {
    const socket = socketRef.current
    if (!socket || socket.readyState !== WebSocket.OPEN) {
      return Promise.resolve('not connected')
    }
    const requestId = crypto.randomUUID()
    return new Promise((resolve) => {
      answers.current.set(requestId, resolve)
      socket.send(JSON.stringify({ type: 'order', requestId, order }))
    })
  }, [])

  /**
   * Founds the Player's realm with these names (`CONTEXT.md`: Realm name). Resolves with the
   * server's reason when it is refused, or undefined once the world arrives.
   */
  const found = useCallback((realmName: string, leaderName: string) => {
    const socket = socketRef.current
    if (!socket || socket.readyState !== WebSocket.OPEN) {
      return Promise.resolve<string | undefined>('not connected')
    }
    const requestId = `found-${crypto.randomUUID()}`
    return new Promise<string | undefined>((resolve) => {
      answers.current.set(requestId, resolve)
      socket.send(JSON.stringify({ type: 'found', requestId, realmName, leaderName }))
    })
  }, [])

  /** Takes the first-day card the server answered a request with (`api.firstDayDone`). */
  const setFirstDay = useCallback((firstDay: FirstDay) => {
    setWorld((w) => w && { ...w, firstDay })
  }, [])

  /** Takes the first-hour card the server answered a request with (`api.hideFirstHour`). */
  const setFirstHour = useCallback((firstHour: FirstHour) => {
    setWorld((w) => w && { ...w, firstHour })
  }, [])

  return {
    world,
    founding,
    status,
    sendOrder,
    found,
    memories,
    runs,
    scriptLogs,
    watchScript,
    watchCity,
    watchEnded,
    setFirstDay,
    setFirstHour,
  }
}
