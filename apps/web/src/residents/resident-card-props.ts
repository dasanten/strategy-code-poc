import type {
  Resident,
  GearCondition,
  City,
  SeenVessel,
  Carriage,
  VesselKind,
  SeenHorse,
  ScriptSummary,
  Building,
  Waypoint,
  Pile,
  GoodsSpot,
  Stock,
  KnownNode,
  BuildingKind,
  WallMaterial,
  Good,
  TrainingSubject,
  SeenResident,
} from '@csp/shared-types'
import type { Picking, HaulSetup } from './picking.js'
import { MEND, type SlotView } from './equipment-view.js'
import type { RelocateChoice } from './relocate-view.js'
import type { ReactNode } from 'react'
import type { CardSections } from './residents-view.js'
import type { ActionId } from '../screen/selection-view.js'
import type { PlanItem } from '../queue/plan-blocks.js'
import type { FetchChoice } from './fetch-view.js'
import type { QueuePlan } from '../queue/queue-view.js'

/** What a resident card shows and the orders it gives (`ResidentCard`). */
export interface ResidentCardProps {
  /** The condition of their gear comes for your own residents only (`CONTEXT.md`: Wear). */
  resident: Resident & { condition?: GearCondition }
  /** About how many ticks until they arrive where they walk, ride or drive (`arrivalTicks`). */
  arrivesIn?: (r: Resident) => number | undefined
  leaderId: string
  /**
   * The cities the Player knows, in sight or remembered: to name the city the resident lives in
   * and the one they relocate to.
   */
  cities: readonly Pick<City, 'id' | 'name'>[]
  tick: number
  /** The map is waiting for a tile to walk or drive to, or for a haul route's other stop. */
  picking: Picking
  /** Starts (or cancels) picking a tile to walk to. */
  onWalkTo: () => void
  /** A boat of their realm beside them, to load and unload (`CONTEXT.md`: Beside a vessel). */
  boat?: SeenVessel
  /** A carriage on the resident's tile, if one is in sight. */
  carriage: Carriage | undefined
  /** That carriage is another organization's, not theirs to drive or haul with. */
  carriageTheirs?: boolean
  /** Starts (or cancels) picking a tile to drive the carriage to. */
  onDriveTo: () => void
  /**
   * Another organization's carriage on the resident's tile, and why it can't be taken now, if so
   * (`CONTEXT.md`: Stealing a carriage or horse).
   */
  driveOff?: { problem: string | undefined }
  /** Starts (or cancels) picking a tile to drive that carriage off to. */
  onDriveOff?: () => void
  /**
   * The realm's carriage on their tile with no horse of the realm's and another organization's
   * horse to steal for it, and why it can't be taken now, if so.
   */
  hitchOff?: { problem: string | undefined }
  /** Starts (or cancels) picking a tile to drive that carriage to with that horse. */
  onHitchOff?: () => void
  /** Another organization's free horse on their tile, and why it can't be taken now, if so. */
  stealHorse?: { problem: string | undefined }
  /** Orders them to steal that horse by mounting it. */
  onStealHorse?: () => void
  /** Starts (or cancels) picking the other stop of a haul route carrying these goods. */
  onHaulTo: (setup: HaulSetup) => void
  /** Starts (or cancels) picking the two ends of a road to build along a line (Build line). */
  onRoadTo: () => void
  /** Starts (or cancels) picking the two ends of a wall to build along a line (Build line). */
  onWallTo: () => void
  /** Orders the resident to stop what they are doing. */
  onStop: () => void
  /** Orders the Player's Leader to rally the crew where they stand (`CONTEXT.md`: Rallying the crew). */
  onRally?: () => void
  /** The Player's Zeal (`CONTEXT.md`: Zeal), for the Leader's Rally the crew row. */
  zeal?: number
  /**
   * A horse of the realm on the resident's tile that pulls no carriage and nobody rides, if one is
   * in sight (`CONTEXT.md`: Riding).
   */
  horseToRide: { id: string } | undefined
  /** A carriage of the realm on the resident's tile (`CONTEXT.md`: Passenger), to board. */
  carriageToBoard: { id: string } | undefined
  /** A boat of the realm beside the resident with room (`CONTEXT.md`: Beside a vessel), to board. */
  boatToBoard?: { id: string; kind?: VesselKind } | undefined
  /** A boat of the realm the resident is aboard or beside, to row, and why they can't now (`CONTEXT.md`: Rowing). */
  boatToRow?: { id: string; problem?: string; ship?: boolean }
  /**
   * Another organization's boat (or nobody's) beside the resident, to row off, and why it can't be
   * taken now, if so (`CONTEXT.md`: Stealing a carriage or horse, its vessel part).
   */
  rowOff?: { problem: string | undefined }
  /** Starts (or cancels) picking a tile to row that boat off to. */
  onRowOff?: () => void
  /** Starts (or cancels) picking a tile to row the boat to. */
  onRowTo?: () => void
  /** Orders the resident to board that carriage, or with none to get off the one they are on. */
  onBoard: (carriageId?: string, asCrew?: boolean) => void
  /**
   * A carriage of the realm on the resident's tile with a horse hitched to it, to unhitch
   * (`CONTEXT.md`: Hitched horse).
   */
  carriageToUnhitch: { id: string } | undefined
  /** Orders the resident to unhitch the horse from that carriage. */
  onUnhitch: (carriageId: string) => void
  /** The carriage on the resident's tile and the horses that can pull it (`hitchChoice`). */
  toHitch: { carriageId: string; horses: SeenHorse[] } | undefined
  /** Orders the resident to hitch that horse to that carriage. */
  onHitch: (carriageId: string, horseId: string) => void
  /** Orders the resident to mount that horse, or with none to dismount. */
  onRide: (horseId?: string) => void
  /** The Player's script library, to pick a script to run. */
  scripts: ScriptSummary[]
  /** The buildings in sight, to name where the resident stores or fetches goods. */
  buildings?: Building[]
  /** The buildings remembered out of sight, to name queue steps acting there. */
  lastSeen?: Building[]
  /** The Player's waypoints, to name steps at one (`CONTEXT.md`: Waypoint). */
  waypoints?: readonly Waypoint[]
  /** Orders the resident to run a script (`CONTEXT.md`: Running a script). */
  onRunScript: (scriptId: number) => void
  /**
   * Picks the script one of the Player's own residents runs when struck, null for Defend
   * (`CONTEXT.md`: Defence script); without it the card offers no picker.
   */
  onSetDefenceScript?: (scriptId: number | null) => void
  /**
   * Picks what one of the Player's own residents runs when an alarm reaches them, `none` for
   * nothing, null for Alarm (default) (`CONTEXT.md`: Alarm script).
   */
  onSetAlarmScript?: (scriptId: number | 'none' | null) => void
  /** Opens a script in the library, such as the one the resident's task runs. */
  onEditScript: (scriptId: number) => void
  /** Why the last order was turned down, if it was. */
  orderError: string | undefined
  /** Goods lying on the resident's tile, if any are in sight. */
  pile: Pile | undefined
  /** The storage on the resident's tile, if there is one: a storage, or a stable's. */
  storage: Building | undefined
  /** Orders the resident to take goods from a spot on their tile. */
  onPickUp: (from: GoodsSpot, goods: Stock) => void
  /**
   * Moves goods straight between the haven's storage and the ship docked there, onto the ship or
   * with `unload` off it (`CONTEXT.md`: Docked).
   */
  onLoad?: (vesselId: string, goods: Stock, unload: boolean) => void
  /** Orders the resident to put carried goods at a spot on their tile. */
  onDrop: (to: GoodsSpot, goods: Stock) => void
  /** The building or construction site on the resident's tile, if one is in sight. */
  building: Building | undefined
  /** The road or road site on the resident's tile, if one is in sight; it may share the tile. */
  road: Building | undefined
  /** The explored terrain beneath the resident's tile, if known: a road on Mountain takes more work. */
  terrain?: number
  /** The carriage site on the resident's tile, if one is in sight; it may share a stable's tile. */
  carriageSite: Building | undefined
  /** The resource node on the resident's tile, if the Player knows of one. */
  node: KnownNode | undefined
  /** Orders the resident to build on their tile, or to join the site there. */
  onBuild: (kind: BuildingKind, material?: WallMaterial) => void
  /** Starts picking a tile on the map to build `kind` there (`buildAt`). */
  onBuildElsewhere?: (kind: BuildingKind, material?: WallMaterial) => void
  /**
   * The realm's storages they can fetch from, nearest first, with what each holds
   * (`fetchChoices`); undefined for others' residents.
   */
  fetchFrom?: FetchChoice[]
  /** Sends them to fetch a good from a storage as an errand (`CONTEXT.md`: Errand). */
  onFetch?: (storageId: string, good: Good) => void
  /** Why a kind can't be laid out from the resident's tile, as far as the Player knows. */
  buildProblem?: (kind: BuildingKind, material?: WallMaterial) => string | undefined
  /** Residents in sight working the building on the resident's tile. */
  workers: number
  /** Realms whose residents in sight work it: who holds it (`CONTEXT.md`: Holding a workplace). */
  holders: string[]
  /** The Player's realm. */
  realmId: string
  /** Orders the resident to work the workplace on their tile, making `makes` at a smithy. */
  onWork: (makes?: Good | typeof MEND) => void
  /** Gives the resident the Feed the stable task for the stable they stand in. */
  onFeedStable: (stableId: string) => void
  /** Gives the resident the Train task for the training ground they stand on. */
  onTrain: (groundId: string) => void
  /** Gives the resident the Explore task. */
  onExplore: () => void
  /** Gives the resident the Gather task, its form first (`CONTEXT.md`: Gather). */
  onGather: () => void
  /** Orders the resident to teach `subject` at the training ground they stand on. */
  onTeach: (groundId: string, subject: TrainingSubject) => void
  /** Orders the resident to tear down the building or site on their tile. */
  onTearDown: (buildingId: string) => void
  /** Horses in sight, to pick two in the stable on the resident's tile to breed. */
  horses: SeenHorse[]
  /** Orders the resident to breed two horses at the stable on their tile. */
  onBreed: (stableId: string, horseIds: [string, string]) => void
  /** The Player's residents in sight, to pick a partner from. */
  residents: Resident[]
  /** Orders the resident to pair with another of the Player's residents. */
  onPair: (partnerId: string) => void
  /** Residents of other realms, or of none, in sight: whom the resident can attack. */
  others: SeenResident[]
  /** Tiles along each side of the map, to tell who is nearest. */
  mapSize: number
  /** Orders the resident to attack another realm's resident, or to break a wall or gate. */
  onAttack: (targetId: string) => void
  /** Orders the resident to Feed someone Down or a horse next to them. */
  onFeed?: (targetId: string, units: number) => void
  /**
   * Orders the resident to swap a good they carry into a slot, or with `null` to take the slot's
   * item off (`CONTEXT.md`: Equipment).
   */
  onEquip?: (slot: SlotView['slot'], good: Good | null) => void
  /** Finished walls and gates in sight of other realms' cities, or of none. */
  walls: Building[]
  /** Orders the resident to climb over a wall or gate next to them. */
  onClimb: (wallId: string) => void
  /**
   * For one of the Player's own residents who isn't their Leader: why they can't be made Leader
   * now, if they can't (`makeLeaderProblem`). Undefined for the Leader and others' residents.
   */
  makeLeader:
    | { problem: string | undefined; heir?: { problem: string | undefined; named: boolean } }
    | undefined
  /** The Player's Leader's name, for the handover's confirm. */
  leaderName: string | undefined
  /** Orders the Leader to hand the realm over to this resident (`CONTEXT.md`: Leader handover). */
  onMakeLeader: () => void
  /** The name of the realm's heir, if it has one other than this resident (`CONTEXT.md`: Heir). */
  heirName?: string
  /** Names this resident the realm's heir (`CONTEXT.md`: Heir). */
  onNameHeir?: () => void
  /** Clears the realm's heir, this resident (`CONTEXT.md`: Heir). */
  onClearHeir?: () => void
  /**
   * For one of the Player's own residents: the realm's other cities to relocate them to
   * (`relocateChoices`) and why they can't be told to at all, if they can't
   * (`CONTEXT.md`: Relocate). Undefined for others' residents.
   */
  relocate?: { choices: RelocateChoice[]; problem: string | undefined }
  /** Orders the resident to relocate to another city of the realm (`CONTEXT.md`: Relocate). */
  onRelocate?: (cityId: string) => void
  /**
   * For one of the Player's own residents: whether renaming them needs a realm name too (the
   * Leader of an unnamed realm). Undefined for others' residents, who can't be renamed.
   */
  rename: { needsRealmName: boolean } | undefined
  /** Renames the resident (`CONTEXT.md`: Renaming a resident), naming the realm when it asks. */
  onRename: (name: string, realmName?: string) => void
  /** Closes the card. */
  onClose: () => void
  /** The Creative section, for an admin on a creative server (`CreativeResidentActions`). */
  creative?: ReactNode
  /** The open tab and panel, kept by the caller so they stay from one selected unit to the next. */
  sections: CardSections<ActionId>
  onSections: (sections: CardSections<ActionId>) => void
  /** The fields for the params of the script they run (`ScriptParamFields`), if any. */
  scriptParams?: ReactNode
  /** How the script they run last ran (`ScriptRunInfo`), for the Player running it. */
  scriptRun?: ReactNode
  /** The memory of the script they run (`ScriptMemoryTree`), for the Player running it. */
  scriptMemory?: ReactNode
  /** Their script log (`ScriptLog`), for the Player owning them, running a script or not. */
  scriptLog?: ReactNode
  /** Orders the resident to store what they carry at the nearest storage (`STORE_ALL`). */
  onStore?: () => void
  /**
   * Edits the resident's queue to these steps, and loop when given (`CONTEXT.md`: Queue); for a
   * resident with no queue, or with a repeat block among them, opens a draft of them instead
   * (`CONTEXT.md`: Queue draft).
   */
  onEditQueue?: (items: PlanItem[], loop?: boolean) => void
  /** The resident's queue draft waiting for Start queue, if one is open. */
  queuePlan?: QueuePlan
  /** Edits or discards (undefined) that draft. */
  onPlanQueue?: (plan: QueuePlan | undefined) => void
  /** Start queue: gives the resident the draft, its repeat blocks as they are, as their queue. */
  onGivePlan?: () => void
  /** Edit as draft: copies the running queue into a draft; the queue runs on. */
  onDraftQueue?: () => void
  /** The queue planner's Add step (`AddStep`), under the queue. */
  addStep?: ReactNode
  /** Shrunk to its header while the map waits for a target (ADR 0012: pick mode). */
  collapsed?: boolean
}
