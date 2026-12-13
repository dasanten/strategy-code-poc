// The card for a tile with no resident of the Player's picked on it (`TileCard`), its rows from
// `describe-tile.ts` and `tile-actions.ts` (part of `SelectionCard.tsx`).

import { useState, type ReactNode } from 'react'
import { canHandle } from '@csp/lang-wasm'
import type {
  Building,
  BuildingKind,
  GoodsSpot,
  Resident,
  ResourceKind,
  Stock,
  Waypoint,
} from '@csp/shared-types'
import { BuildingInfo } from '../../building/BuildingInfo.js'
import { CustomiseButton, taskStart } from '../../script/Customise.js'
import { TileGoods } from '../../residents/Residents.js'
import { BUILDING_ART, NODE_ART, UNIT_ART } from '../../map/art.js'
import {
  feedTargets,
  tileActions,
  thiefAmong,
  thiefOf,
  unhitcherOf,
  boaterOf,
  pusherOf,
  type TileCard as TileCardData,
} from '../selection-view.js'
import { meterClass, pct } from '../../transport/Horses.js'
import { WaypointNameForm, addProblem } from '../../realm/Waypoints.js'
import { suggestedWaypointName } from '../../realm/waypoints-view.js'
import { ActionRows, FeedBlock, SelectionCard, useEscapeClosesPanel } from '../SelectionCard.js'
import {
  CardListBlock,
  CarriageBlock,
  CityRenameBlock,
  HorseRenameBlock,
  SiteBlock,
  capital,
} from './TileCardBlocks.js'

/**
 * The card for a tile with no resident of the Player's picked on it: a building or site, a
 * carriage, goods on the ground, a resource node or strangers, and what can be done from here.
 */
export function TileCard({
  card,
  building,
  nodeKind,
  buildingNode,
  actor,
  tick,
  orderError,
  onClose,
  onSendHere,
  onWorkHere,
  onBuildHere,
  onSetGate,
  onOpenCity,
  onRenameCity,
  onRenameHorse,
  onSelectResident,
  onOpenHorse,
  onUnhitch,
  onBoard,
  onDriveOff,
  onHitchOff,
  onStealHorse,
  onCrew,
  onPush,
  onTearDownMachine,
  onRam,
  onThrow,
  tile,
  waypoints,
  workSettings,
  realmOrders,
  mapSize,
  onAddWaypoint,
  onFeed,
  onPickUp,
  onRepair,
  onRally,
  realm,
  creative,
}: {
  card: TileCardData
  /** The building the card is named after, for its icon. */
  building: Building | undefined
  /** The Work settings panel of a workplace or site of one (`WorkSettings`), if any. */
  workSettings?: ReactNode
  /** In realm control mode, the orders about the building that end in the who-list (`BuildingOrders`). */
  realmOrders?: ReactNode
  nodeKind: keyof typeof NODE_ART | undefined
  /** The node under the building's footprint, which picks what a mine yields. */
  buildingNode?: ResourceKind
  /** The resident picked last, to send here. */
  actor: Resident | undefined
  tick: number
  orderError: string | undefined
  onClose: () => void
  onSendHere: () => void
  /** Sends the resident picked last to work the workplace on the tile (`CONTEXT.md`: Work here). */
  onWorkHere?: (buildingId: string) => void
  /** Has the actor build a node's workplace with the north-west tile of its footprint `at`. */
  onBuildHere: (building: BuildingKind, at: { x: number; y: number }) => void
  onSetGate: (gateId: string, open: boolean) => void
  /** Opens the city inspector at a city, scrolled to one of its buildings when given. */
  onOpenCity: (cityId: string, buildingId?: string) => void
  /** Renames a city of the Player's realm (`CONTEXT.md`: Renaming a city). */
  onRenameCity: (cityId: string, name: string) => void
  /** Renames a horse of the Player's realm (`CONTEXT.md`: Renaming a horse). */
  onRenameHorse: (horseId: string, name: string) => void
  /** Picks one of the Player's residents, such as a carriage's passenger. */
  onSelectResident: (id: string) => void
  /** Shows one of the Player's horses in the Horses tab. */
  onOpenHorse: (id: string) => void
  /** Orders a resident to unhitch the horse from a carriage (`CONTEXT.md`: Hitched horse). */
  onUnhitch: (carriageId: string, residentId: string) => void
  /** Orders a resident to board the boat beside them, or with none to get off (`CONTEXT.md`: Beside a vessel). */
  onBoard?: (vesselId: string | undefined, residentId: string) => void
  /**
   * Has a resident on the tile start driving off in the carriage there, by picking where to
   * (`CONTEXT.md`: Stealing a carriage or horse).
   */
  onDriveOff: (residentId: string) => void
  /**
   * Has a resident on the tile start driving the realm's carriage there off with another
   * organization's horse, by picking where to.
   */
  onHitchOff: (residentId: string) => void
  /** Orders a resident on the tile to steal the horse there by mounting it. */
  onStealHorse: (horseId: string, residentId: string) => void
  /**
   * Orders a resident to join the crew of a siege machine of the realm, walking onto it
   * (`CONTEXT.md`: Siege machine).
   */
  onCrew?: (machineId: string, residentId: string) => void
  /** Has one of a siege machine's crew start pushing it, by picking where to. */
  onPush?: (machineId: string, residentId: string) => void
  /** Orders a resident on a siege machine's tile to tear it down. */
  onTearDownMachine?: (machineId: string, residentId: string) => void
  /** Has one of a ram's crew swing it at the wall or gate next to it (`CONTEXT.md`: Ram). */
  onRam?: (machineId: string, residentId: string, targetId: string) => void
  /** Has one of a catapult's crew aim it, by picking the wall to throw Stone at (`CONTEXT.md`: Catapult). */
  onThrow?: (machineId: string, residentId: string) => void
  /** The tile the card is for. */
  tile: { x: number; y: number }
  /** The Player's waypoints, for a new one's name and the cap (`CONTEXT.md`: Waypoint). */
  waypoints: readonly Waypoint[]
  /** Tiles along each side of the map, to tell who is next to whom. */
  mapSize: number
  /** Puts a waypoint named `name` on the tile; resolves with why it was turned down, if it was. */
  onAddWaypoint: (name: string) => Promise<string | undefined>
  /** Orders the actor to Feed someone Down or a horse on the tile. */
  onFeed?: (targetId: string, units: number) => void
  /** Orders one of the Player's residents to take goods from a spot on their tile. */
  onPickUp: (residentId: string, from: GoodsSpot, goods: Stock) => void
  /** Gives the actor the Repair task for a worn building, wall, gate or road on the tile. */
  onRepair?: (buildingId: string) => void
  /** Has the Player's Leader rally the crew there, or stop (`CONTEXT.md`: Rallying the crew). */
  onRally?: (leaderId: string, stop: boolean) => void
  /** The realm orders about the tile in realm control mode (`RealmTileOrders`), if any. */
  realm?: ReactNode
  /** The Creative section, for an admin on a creative server (`CreativeSection`), if any. */
  creative?: ReactNode
}) {
  const actions = tileActions(card, actor, tick, mapSize)
  const [open, setOpen] = useState<string | undefined>()
  const shown = actions.some((a) => a.id === open) ? open : undefined
  useEscapeClosesPanel(shown !== undefined, () => setOpen(undefined))
  const icon =
    card.what === 'building' && building
      ? BUILDING_ART[building.kind]
      : card.what === 'node' && nodeKind
        ? NODE_ART[nodeKind]
        : card.what === 'horses'
          ? UNIT_ART.horse
          : undefined
  return (
    <SelectionCard
      rel={card.rel}
      icon={icon}
      title={card.title}
      lines={card.lastSeen ? [card.lastSeen.when] : card.lines.slice(0, 1)}
      onClose={onClose}
    >
      {card.lastSeen && (
        <ul className="sel-facts sel-past" aria-label="As last seen">
          {card.lastSeen.lines.map((l, i) => (
            <li key={i}>{l}</li>
          ))}
        </ul>
      )}
      {card.lastSeen?.sites?.map((site, i) => (
        <SiteBlock key={i} site={site} past />
      ))}
      {card.lastSeen?.lists.map((list, i) => (
        <CardListBlock key={i} list={list} past onOpen={() => {}} />
      ))}
      {card.lines.length > (card.lastSeen ? 0 : 1) && (
        <ul className="sel-facts">
          {/* By place, not text: horses alike give the same line twice. */}
          {card.lines.map((l, i) => (i === 0 && !card.lastSeen ? null : <li key={i}>{l}</li>))}
        </ul>
      )}
      {card.sites?.map((site, i) => (
        <SiteBlock key={i} site={site} />
      ))}
      {card.carriage && (
        <CarriageBlock
          carriage={card.carriage}
          // On its own card the card's head already names it.
          head={card.what !== 'carriage'}
          onSelectResident={onSelectResident}
          onOpenHorse={onOpenHorse}
        />
      )}
      {card.stableFood && (
        <div className="vital card-food">
          <div className="vital-head">
            <span className="muted">Food</span>
            <span className="mono">{card.stableFood.units}</span>
          </div>
          <span className="meter big" aria-label={`Food ${pct(card.stableFood.share)}`}>
            <span
              className={meterClass(card.stableFood.share)}
              style={{ width: pct(card.stableFood.share) }}
            />
          </span>
          <span className="small muted">{capital(card.stableFood.lasts)}</span>
        </div>
      )}
      {card.lists?.map((list, i) => (
        <CardListBlock
          key={i}
          list={list}
          onOpen={(row) => (row.opens === 'horse' ? onOpenHorse(row.id) : onSelectResident(row.id))}
        />
      ))}
      {card.downGoods?.map((d) => {
        // The resident picked last takes it when they are on the tile, else the first one there.
        const taker = d.takers.find((r) => r.id === actor?.id) ?? d.takers[0]
        return (
          <section
            key={d.residentId}
            className="inspector-block"
            aria-label={`Carried by ${d.name}`}
          >
            <TileGoods
              title={`Carried by ${d.name}, Down${taker ? ` · ${taker.name} picks up` : ''}`}
              stock={d.goods}
              spot={{ kind: 'resident', residentId: d.residentId }}
              onPickUp={(from, goods) => taker && onPickUp(taker.id, from, goods)}
              refused={(good) => !taker || !canHandle(taker, tick, [good])}
            />
            {!taker && <p className="muted small">Anyone of yours on this tile can pick it up.</p>}
          </section>
        )
      })}
      {card.occupation && (
        <p className={`occupation${card.occupation.warning ? ' warn' : ''}`}>
          {card.occupation.text}
        </p>
      )}
      {card.what === 'building' && building && (
        <BuildingInfo
          kind={building.kind}
          node={buildingNode}
          site={building.site ? building : undefined}
        />
      )}
      {card.what === 'building' && workSettings}
      {realm}
      {card.what === 'building' && realmOrders}
      {creative}
      {actions.length > 0 && (
        <ActionRows
          actions={actions}
          open={shown}
          // A siege machine's orders two to a row, as on the artboard's Ram card.
          grid={card.machine?.own ? { wide: true } : undefined}
          onAction={(a) => {
            if (a.opens) setOpen(shown === a.id ? undefined : a.id)
            if (a.id === 'sendHere') onSendHere()
            if (a.id === 'workHere' && card.workHere) onWorkHere?.(card.workHere.buildingId)
            if (a.id === 'repair' && card.repair) onRepair?.(card.repair.buildingId)
            if ((a.id === 'rally' || a.id === 'stop') && card.rally)
              onRally?.(card.rally.leaderId, a.id === 'stop')
            if (a.id === 'build' && card.buildHere?.at)
              onBuildHere(card.buildHere.kind, card.buildHere.at)
            if (a.id === 'gate' && card.gate) onSetGate(card.gate.id, !!card.gate.closed)
            if (a.id === 'openCity' && card.city) onOpenCity(card.city.id)
            if (a.id === 'tradeHere' && card.tradeHere)
              onOpenCity(card.tradeHere.cityId, card.tradeHere.buildingId)
            const unhitcher = unhitcherOf(card, actor)
            if (a.id === 'unhitch' && card.unhitch && unhitcher)
              onUnhitch(card.unhitch.carriageId, unhitcher)
            const boater = boaterOf(card, actor)
            if (a.id === 'board' && card.boat && boater)
              onBoard?.(boater.getOff ? undefined : card.boat.vesselId, boater.id)
            const thief = thiefOf(card, actor)
            if (a.id === 'driveOff' && thief) onDriveOff(thief.id)
            const hitcher = thiefAmong(card.hitchOff?.residents, actor)
            if (a.id === 'hitchOff' && hitcher) onHitchOff(hitcher.id)
            const rider = thiefAmong(card.stealHorse?.residents, actor)
            if (a.id === 'stealHorse' && rider && card.stealHorse)
              onStealHorse(card.stealHorse.horseId, rider.id)
            const machine = card.machine
            if (a.id === 'crew' && machine && actor) onCrew?.(machine.id, actor.id)
            const pusher = pusherOf(card, actor)
            if (a.id === 'push' && machine && pusher) onPush?.(machine.id, pusher)
            if (a.id === 'tearDown' && machine && actor) onTearDownMachine?.(machine.id, actor.id)
            if (a.id === 'ram' && machine?.ramAt && pusher)
              onRam?.(machine.id, pusher, machine.ramAt.id)
            if (a.id === 'throw' && machine?.throws && pusher) onThrow?.(machine.id, pusher)
          }}
          beside={(a) =>
            a.id === 'build' &&
            card.buildHere?.at && (
              <CustomiseButton
                order={taskStart('build')}
                of={a.label}
                disabled={a.disabled}
                give={() => onBuildHere(card.buildHere!.kind, card.buildHere!.at!)}
              />
            )
          }
        />
      )}
      {shown === 'renameCity' && card.renameCity && (
        <CityRenameBlock
          // Starts again from the new name once the rename comes back.
          key={card.renameCity.name}
          name={card.renameCity.name}
          onRename={(name) => {
            setOpen(undefined)
            onRenameCity(card.renameCity!.id, name)
          }}
        />
      )}
      {shown === 'feed' && actor && onFeed && (
        <FeedBlock
          targets={feedTargets(card, actor)}
          food={actor.carried.food ?? 0}
          onFeed={(targetId, units) => {
            setOpen(undefined)
            onFeed(targetId, units)
          }}
        />
      )}
      {shown === 'renameHorse' && card.renameHorses && (
        <HorseRenameBlock
          // Starts again from the new names once the rename comes back.
          key={card.renameHorses.map((h) => h.name).join('|')}
          horses={card.renameHorses}
          onRename={(horseId, name) => {
            setOpen(undefined)
            onRenameHorse(horseId, name)
          }}
        />
      )}
      {shown === 'addWaypoint' && (
        <section className="inspector-block" aria-label="Add a waypoint">
          <div className="panel-head">
            <h3>Add a waypoint here</h3>
            <span className="small muted">only you see it</span>
          </div>
          <WaypointNameForm
            // Starts again for the next one once a waypoint is added.
            key={waypoints.length}
            initial={suggestedWaypointName(waypoints)}
            submitLabel="Add waypoint"
            problem={addProblem(waypoints, tile.x, tile.y, mapSize)}
            onSubmit={async (name) => {
              const turnedDown = await onAddWaypoint(name)
              if (!turnedDown) setOpen(undefined)
              return turnedDown
            }}
          />
        </section>
      )}
      <p className="muted small" role="status">
        {orderError
          ? `Order turned down: ${orderError}`
          : actor
            ? `Close this card to go back to ${actor.name}.`
            : realm
              ? 'Each order here goes on to the who-list: who does it.'
              : 'Pick one of your residents to send them here.'}
      </p>
    </SelectionCard>
  )
}
