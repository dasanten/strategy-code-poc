import type { Resident } from '@csp/shared-types'
import { useState, type FormEvent } from 'react'
import { canWork, nameProblem } from '@csp/lang-wasm'
import { labelled } from './name-labels.js'
import { pairingTicksLeft, aboutTime } from './estimates.js'
import { familyLine } from './resident-labels.js'
import { CARRYING_DAYS, RESIDENT_NAME_MAX_LENGTH, REALM_NAME_MAX_LENGTH } from '@csp/balance'
import { PanelFoot } from '../screen/CommandBar.js'
import type { RelocateChoice } from './relocate-view.js'

/**
 * Pairing (`CONTEXT.md`: Pairing): pick another adult of the resident's city to pair with, or see
 * whom they are paired with and when their next child can come.
 */
export function PairBlock({
  resident,
  tick,
  residents,
  onPair,
}: {
  resident: Resident
  tick: number
  residents: Resident[]
  onPair: (partnerId: string) => void
}) {
  const [partnerId, setPartnerId] = useState('')
  if (!canWork(resident, tick) || resident.cityId === null) return null
  const o = resident.pair
  const partner = o ? residents.find((x) => x.id === o.partnerId) : undefined
  const choices = labelled(
    residents.filter(
      (x) =>
        x.id !== resident.id && x.cityId === resident.cityId && canWork(x, tick) && !x.carrying,
    ),
    tick,
  )
  const wait = o ? pairingTicksLeft(o.since, tick) : 0
  const expecting = resident.carrying || partner?.carrying
  return (
    <section className="inspector-block" aria-label="Pairing">
      <p className="muted small">One child per pair; pair again for another.</p>
      {expecting ? (
        <p className="muted small">{familyLine(resident, residents, tick)}.</p>
      ) : (
        o && (
          <p className="muted small">
            Paired with {partner?.name ?? 'someone out of sight'}.{' '}
            {wait > 0 ? `In ${aboutTime(wait)}` : 'Now'}, once the city has free housing and a food
            surplus, one of them starts carrying a child for {CARRYING_DAYS} game days; the other
            keeps working.
          </p>
        )
      )}
      <select aria-label="Partner" value={partnerId} onChange={(e) => setPartnerId(e.target.value)}>
        <option value="">Pick a partner…</option>
        {choices.map((x) => (
          <option key={x.id} value={x.id}>
            {x.name}
          </option>
        ))}
      </select>
      <PanelFoot>
        <button
          type="button"
          className="primary"
          disabled={!partnerId || !!resident.carrying}
          onClick={() => onPair(partnerId)}
        >
          Pair
        </button>
      </PanelFoot>
      {resident.carrying ? (
        <span className="muted small">Not while carrying a child.</span>
      ) : (
        !partnerId && <span className="muted small">Pick a partner first.</span>
      )}
    </section>
  )
}

/**
 * Relocating a resident (`CONTEXT.md`: Relocate): the realm's other cities with their free housing,
 * counting those already on their way there; a city the order can't go to is greyed out with the
 * reason. They walk there and move in on stepping into its area.
 */
export function RelocateBlock({
  resident,
  choices,
  onRelocate,
}: {
  resident: Resident
  choices: RelocateChoice[]
  onRelocate: (cityId: string) => void
}) {
  const o = resident.order
  const going = o?.kind === 'relocate' ? choices.find((c) => c.id === o.cityId) : undefined
  return (
    <section className="inspector-block" aria-label="Relocate">
      {going && <p className="muted small">Relocating to {going.name}.</p>}
      <p className="small">
        {resident.name} walks there and moves in on stepping into its area, if it still has free
        housing then. Moving ends a pair.
      </p>
      <CityPicker choices={choices} onRelocate={onRelocate} />
    </section>
  )
}

/**
 * Relocating a group from the group card (`CONTEXT.md`: Group, Relocate): the same picker, a city
 * counting as full unless all of them fit; or why none of them can relocate.
 */
export function GroupRelocateBlock({
  count,
  choices,
  problem,
  onRelocate,
}: {
  count: number
  choices: RelocateChoice[]
  problem: string | undefined
  onRelocate: (cityId: string) => void
}) {
  return (
    <section className="inspector-block" aria-label="Relocate">
      {problem ? (
        <p className="muted small">Can’t relocate: {problem}.</p>
      ) : (
        <>
          <p className="small">
            All {count} walk there and move in on stepping into its area, while it still has free
            housing; anyone left over keeps their old city. Moving ends a pair.
          </p>
          <CityPicker choices={choices} onRelocate={onRelocate} />
        </>
      )}
    </section>
  )
}

/** The realm's cities to relocate to, each with its free housing or why it can't be picked. */
export function CityPicker({
  choices,
  onRelocate,
}: {
  choices: RelocateChoice[]
  onRelocate: (cityId: string) => void
}) {
  const [cityId, setCityId] = useState('')
  const picked = choices.find((c) => c.id === cityId && !c.problem)
  return (
    <div className="order-buttons">
      <select aria-label="City" value={cityId} onChange={(e) => setCityId(e.target.value)}>
        <option value="">Pick a city…</option>
        {choices.map((c) => (
          <option key={c.id} value={c.id} disabled={!!c.problem}>
            {c.name} · {c.problem ?? `${c.room} free housing`}
          </option>
        ))}
      </select>
      <button
        type="button"
        className="primary"
        disabled={!picked}
        onClick={() => picked && onRelocate(picked.id)}
      >
        Relocate
      </button>
    </div>
  )
}

/**
 * Renaming a resident (`CONTEXT.md`): a new name for one of the Player's own, and with it the
 * realm name when this is the Leader of a realm that has none yet (`CONTEXT.md`: Realm name).
 */
export function RenameBlock({
  resident,
  needsRealmName,
  onRename,
}: {
  resident: Resident
  needsRealmName: boolean
  onRename: (name: string, realmName?: string) => void
}) {
  const [name, setName] = useState(resident.name)
  const [realmName, setRealmName] = useState('')
  const problem =
    nameProblem(name, RESIDENT_NAME_MAX_LENGTH) ??
    (needsRealmName ? nameProblem(realmName, REALM_NAME_MAX_LENGTH) : undefined)
  function submit(e: FormEvent) {
    e.preventDefault()
    if (problem) return
    onRename(name.trim(), needsRealmName ? realmName.trim() : undefined)
  }
  return (
    <section className="inspector-block" aria-label="Rename">
      <form className="opanel-form" onSubmit={submit}>
        <label className="fld">
          <span className="lb">New name</span>
          <input
            value={name}
            maxLength={RESIDENT_NAME_MAX_LENGTH}
            aria-label="New name"
            onChange={(e) => setName(e.target.value)}
            required
          />
        </label>
        {needsRealmName && (
          <>
            <p className="small">
              Your realm has no name yet: name it now. Others will know it by this name, and it
              never changes.
            </p>
            <label className="fld">
              <span className="lb">Realm name</span>
              <input
                value={realmName}
                maxLength={REALM_NAME_MAX_LENGTH}
                placeholder="Realm name"
                aria-label="Realm name"
                onChange={(e) => setRealmName(e.target.value)}
                required
              />
            </label>
          </>
        )}
        <PanelFoot>
          <button type="submit" className="primary" disabled={!!problem}>
            Rename
          </button>
        </PanelFoot>
        {problem && <span className="muted small">Can’t rename yet: {problem}.</span>}
      </form>
    </section>
  )
}
