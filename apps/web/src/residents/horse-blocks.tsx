import type { SeenHorse, Resident, Building } from '@csp/shared-types'
import { useState } from 'react'
import { HorsePick } from '../transport/HorsePick.js'
import { PanelFoot } from '../screen/CommandBar.js'
import { horsesIn, keptBreeding, canWork } from '@csp/lang-wasm'
import { keptPair, breedProblem } from '../world/world-rules.js'
import { STABLE_BREED_TICKS } from '../transport/horse-rules.js'
import { Meter } from './Meter.js'
import { pct } from './resident-labels.js'
import { foalLeft } from './estimates.js'
import { STABLE_BREED_DAYS, FOAL_STAT_SPREAD } from '@csp/balance'
import { CustomiseButton, taskStart } from '../script/Customise.js'

/**
 * Hitching (`CONTEXT.md`: Hitched horse): pick which of the realm's free horses on the resident's
 * tile pulls the carriage there, also when only one stands there.
 */
export function HitchBlock({
  horses,
  tick,
  onHitch,
}: {
  horses: SeenHorse[]
  tick: number
  onHitch: (horseId: string) => void
}) {
  const [picked, setPicked] = useState<string>()
  // A horse picked may have gone or been hitched since.
  const chosen = horses.some((h) => h.id === picked) ? picked : undefined
  return (
    <section className="inspector-block" aria-label="Hitch horse">
      <p className="muted small">
        The horse you pick pulls the carriage at once; one already hitched stands free on the tile.
      </p>
      {horses.map((h) => (
        <HorsePick
          key={h.id}
          horse={h}
          tick={tick}
          checked={chosen === h.id}
          onToggle={() => setPicked(chosen === h.id ? undefined : h.id)}
        />
      ))}
      {!chosen && <span className="muted small">Tick the horse to hitch.</span>}
      <PanelFoot>
        <button
          type="button"
          className="primary"
          disabled={!chosen}
          onClick={() => chosen && onHitch(chosen)}
        >
          Hitch
        </button>
      </PanelFoot>
    </section>
  )
}

/**
 * Breeding (`CONTEXT.md`: Breeding): pick two of the Player's horses in the stable on the
 * resident's tile for them to breed, or see how far their breeding has come. A pair whose
 * breeding the stable kept comes first (`keptPair`): it is picked, with how far along it is.
 */
export function BreedBlock({
  resident,
  tick,
  stable,
  horses,
  realmId,
  onBreed,
}: {
  resident: Resident
  tick: number
  stable: Building
  horses: SeenHorse[]
  realmId: string
  onBreed: (stableId: string, horseIds: [string, string]) => void
}) {
  const [picked, setPicked] = useState<string[]>([])
  const own = horsesIn(horses, stable).filter((h) => h.realmId === realmId)
  const o = resident.order
  const breeding = o?.kind === 'breed' && o.stableId === stable.id ? o : undefined
  const kept = breeding ? undefined : keptPair(stable.id, { realmId }, resident.id)
  const keptShare = kept ? keptBreeding(stable, kept)!.progress / STABLE_BREED_TICKS : 0
  const chosen = kept ?? picked
  const pair = chosen.length === 2 ? ([chosen[0]!, chosen[1]!] as [string, string]) : undefined
  const problem = !canWork(resident, tick)
    ? 'children can’t breed horses'
    : pair
      ? breedProblem(stable.id, { realmId }, resident.id, pair)
      : 'pick two horses'
  const toggle = (id: string) =>
    setPicked((p) => (p.includes(id) ? p.filter((x) => x !== id) : [...p, id].slice(-2)))
  return (
    <section className="inspector-block" aria-label="Breed horses">
      {breeding && (
        <Meter
          label="Foal"
          value={pct(breeding.progress / STABLE_BREED_TICKS)}
          share={breeding.progress / STABLE_BREED_TICKS}
          left={foalLeft(breeding.progress)}
        />
      )}
      {kept && (
        <>
          <Meter
            label="Paused"
            value={pct(keptShare)}
            share={keptShare}
            left={`${foalLeft(keptShare * STABLE_BREED_TICKS)} once tended`}
          />
          <p className="muted small">
            The stable kept this pair&apos;s breeding: they carry on with it first.
          </p>
        </>
      )}
      <p className="muted small">
        Tending two fed horses for {STABLE_BREED_DAYS} game days brings a foal with their average
        stats, give or take {FOAL_STAT_SPREAD}. If the resident leaves, the stable keeps how far the
        two have come; it is lost if one of them leaves the stable or dies.
      </p>
      {own.length === 0 && <p className="muted small">No horses of yours in this stable.</p>}
      {own.map((h) => (
        <HorsePick
          key={h.id}
          horse={h}
          tick={tick}
          checked={chosen.includes(h.id)}
          disabled={!!breeding || !!kept}
          onToggle={() => toggle(h.id)}
        />
      ))}
      <PanelFoot>
        <button
          type="button"
          className="primary"
          disabled={!!breeding || !pair || problem !== undefined}
          title={problem}
          onClick={() => pair && onBreed(stable.id, pair)}
        >
          {breeding ? 'Breeding…' : kept ? 'Carry on with these two' : 'Breed these two'}
        </button>
        <CustomiseButton
          order={taskStart('breed')}
          of="Breed horses"
          disabled={!!breeding || !pair || problem !== undefined}
          give={() => pair && onBreed(stable.id, pair)}
        />
      </PanelFoot>
      {!breeding && pair && problem && <p className="muted small">{problem}</p>}
    </section>
  )
}

/**
 * Breeding for a group (`CONTEXT.md`: Breeding, Group): pick two of the Player's horses in a
 * stable some of them stand in; one of them there tends the pair.
 */
export function GroupBreed({
  stable,
  horses,
  tick,
  onBreed,
}: {
  stable: Building
  /** The Player's horses in the stable. */
  horses: SeenHorse[]
  tick: number
  onBreed: (horseIds: [string, string]) => void
}) {
  const [picked, setPicked] = useState<string[]>([])
  const pair = picked.length === 2 ? ([picked[0]!, picked[1]!] as [string, string]) : undefined
  const toggle = (id: string) =>
    setPicked((p) => (p.includes(id) ? p.filter((x) => x !== id) : [...p, id].slice(-2)))
  return (
    <div className="group-breed" aria-label={`Stable at ${stable.x}, ${stable.y}`}>
      <span className="lb">
        Stable at {stable.x}, {stable.y} · {horses.length} of yours
      </span>
      {horses.map((h) => (
        <HorsePick
          key={h.id}
          horse={h}
          tick={tick}
          checked={picked.includes(h.id)}
          onToggle={() => toggle(h.id)}
        />
      ))}
      <PanelFoot>
        <button
          type="button"
          className="primary"
          disabled={!pair}
          onClick={() => {
            if (!pair) return
            setPicked([])
            onBreed(pair)
          }}
        >
          Breed these two
        </button>
        <CustomiseButton
          order={taskStart('breed')}
          of="Breed horses"
          disabled={!pair}
          give={() => {
            if (!pair) return
            setPicked([])
            onBreed(pair)
          }}
        />
      </PanelFoot>
    </div>
  )
}
