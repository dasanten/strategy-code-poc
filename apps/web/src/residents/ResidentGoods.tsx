import type { Resident, GoodsSpot, Good } from '@csp/shared-types'
import { equipmentSlots, swapChoices } from './equipment-view.js'
import { canWork, canHandle, materialsNeeded, putAwayUnits, stockWeight } from '@csp/lang-wasm'
import { goodsIn, kg } from './resident-labels.js'
import { GOOD_LABELS } from '../ui/goods-grid.js'
import { GoodIcon } from '../ui/GoodsGrid.js'
import { EQUIP_TICKS, CARRIAGE_CAPACITY, PASSENGER_WEIGHT } from '@csp/balance'
import { GoodsPick, TileGoods } from './TileGoods.js'
import { vesselName, vesselCapacity } from '../transport/vessels.js'
import type { ResidentCardProps } from './resident-card-props.js'

/**
 * The resident card's Goods panel (`CONTEXT.md`: Equipment, Carrying): what they wear, what they
 * carry with where it can go, and the goods on their tile to take.
 */
export function ResidentGoods({
  card,
  downHere,
}: {
  card: ResidentCardProps
  /** Anyone Down on their tile carrying goods, to take from as from a pile (`CONTEXT.md`: Down). */
  downHere: readonly Pick<Resident, 'id' | 'name' | 'carried'>[]
}) {
  const {
    resident: r,
    tick,
    pile,
    storage,
    onPickUp,
    onLoad,
    onDrop,
    building,
    road,
    carriageSite,
    onEquip,
    carriage,
    boat,
    onStore,
  } = card
  const carried = goodsIn(r.carried)
  const child = !canWork(r, tick)
  // Children pick up and put down only Food (`CONTEXT.md`: Child).
  const refused = (good: Good) => !canHandle(r, tick, [good])
  const childWhy = child ? 'Children handle Food only.' : undefined
  const ground: GoodsSpot = { kind: 'ground' }
  const inStorage: GoodsSpot = { kind: 'storage', storageId: storage?.id ?? '' }
  const site = building?.site ? building : undefined
  const atSite: GoodsSpot = { kind: 'site', siteId: site?.id ?? '' }
  const onCarriage: GoodsSpot = { kind: 'carriage', carriageId: carriage?.id ?? '' }
  const inBoat: GoodsSpot = { kind: 'vessel', vesselId: boat?.id ?? '' }
  const needed = site ? materialsNeeded(site) : {}
  const roadSite = road?.site ? road : undefined
  const atRoadSite: GoodsSpot = { kind: 'site', siteId: roadSite?.id ?? '' }
  const roadNeeded = roadSite ? materialsNeeded(roadSite) : {}
  const atCarriageSite: GoodsSpot = { kind: 'site', siteId: carriageSite?.id ?? '' }
  const carriageNeeded = carriageSite ? materialsNeeded(carriageSite) : {}
  return (
    <>
      <section className="inspector-block" aria-label="Equipped">
        <div className="panel-head">
          <h3>Equipped</h3>
          {r.order?.kind === 'equip' && (
            <span className="muted small">
              {r.order.good ? `Putting on ${GOOD_LABELS[r.order.good]}…` : 'Taking off…'}
            </span>
          )}
        </div>
        <ul className="equipment-slots">
          {equipmentSlots(r.equipped, r.condition).map((s) => {
            const choices = onEquip ? swapChoices(s.slot, r.carried, r.equipped) : []
            const worn = r.equipped?.[s.slot]
            return (
              <li key={s.slot}>
                <span className="equipment-icon">{worn && <GoodIcon good={worn} />}</span>
                <span className="grow">
                  <strong>{s.label}</strong> ·{' '}
                  <span className={s.item ? undefined : 'muted'}>{s.item ?? 'empty'}</span>
                  {s.condition && <span className="muted small"> ({s.condition})</span>}
                </span>
                {choices.length > 0 && (
                  <select
                    aria-label={`Swap into the ${s.label.toLowerCase()} slot`}
                    value=""
                    onChange={(e) => onEquip?.(s.slot, e.target.value as Good)}
                  >
                    <option value="">{s.item ? 'Swap for…' : 'Put on…'}</option>
                    {choices.map((c) => (
                      <option key={c.good} value={c.good}>
                        {c.label}
                      </option>
                    ))}
                  </select>
                )}
                {onEquip && s.item && (
                  <button type="button" className="btn sm" onClick={() => onEquip(s.slot, null)}>
                    Take off
                  </button>
                )}
              </li>
            )
          })}
        </ul>
        {onEquip && (
          <p className="muted small">
            Swapping or taking off takes {EQUIP_TICKS} ticks, and they strike no blows meanwhile.
            What comes off stays carried.
          </p>
        )}
      </section>
      <section className="inspector-block" aria-label="Carrying">
        <div className="panel-head">
          <h3>Carrying</h3>
          {onStore && carried.length > 0 && (
            <button type="button" className="btn sm" onClick={onStore}>
              Store all
            </button>
          )}
        </div>
        {onStore && carried.length > 0 && (
          <p className="muted small">Store all: at the nearest storage, keeping their own Food.</p>
        )}
        {carried.length === 0 && (
          <p className="muted small">
            Nothing. Residents eat only what they carry; at home they take meals from storage.
          </p>
        )}
        <GoodsPick
          label="Carrying"
          goods={carried}
          byDefault={putAwayUnits}
          refused={refused}
          refusedWhy={childWhy}
          actions={(good) => [
            { label: 'Drop', spot: ground },
            ...(storage ? [{ label: 'Store', spot: inStorage }] : []),
            ...((needed[good] ?? 0) > 0 ? [{ label: 'Deliver', spot: atSite }] : []),
            ...((carriageNeeded[good] ?? 0) > 0
              ? [{ label: 'Deliver to carriage site', spot: atCarriageSite }]
              : []),
            ...((roadNeeded[good] ?? 0) > 0
              ? [{ label: 'Deliver to road', spot: atRoadSite }]
              : []),
            ...(carriage ? [{ label: 'Load', spot: onCarriage }] : []),
            ...(boat ? [{ label: 'Load into boat', spot: inBoat }] : []),
          ]}
          onAct={onDrop}
        />
      </section>
      {(pile ||
        storage ||
        site ||
        carriageSite ||
        roadSite ||
        carriage ||
        boat ||
        downHere.length > 0) && (
        <section className="inspector-block" aria-label="On this tile">
          <div className="panel-head">
            <h3>Here</h3>
            <span className="small muted">takes as much as fits</span>
          </div>
          <TileGoods
            title="On the ground"
            stock={pile?.goods}
            spot={ground}
            onPickUp={onPickUp}
            refused={refused}
            refusedWhy={childWhy}
          />
          {storage && (
            <TileGoods
              title={
                storage.kind === 'stable' || storage.kind === 'haven'
                  ? `In the ${storage.kind}`
                  : 'In the storage'
              }
              stock={storage.stock}
              spot={inStorage}
              onPickUp={onPickUp}
              refused={refused}
              refusedWhy={childWhy}
            />
          )}
          {site && (
            <TileGoods
              title="Delivered to the site"
              stock={site.site!.delivered}
              spot={atSite}
              onPickUp={onPickUp}
              refused={refused}
              refusedWhy={childWhy}
            />
          )}
          {carriageSite && (
            <TileGoods
              title="Delivered to the carriage site"
              stock={carriageSite.site!.delivered}
              spot={atCarriageSite}
              onPickUp={onPickUp}
              refused={refused}
              refusedWhy={childWhy}
            />
          )}
          {roadSite && (
            <TileGoods
              title="Delivered to the road site"
              stock={roadSite.site!.delivered}
              spot={atRoadSite}
              onPickUp={onPickUp}
              refused={refused}
              refusedWhy={childWhy}
            />
          )}
          {carriage && (
            <TileGoods
              title={`On the carriage · ${kg(stockWeight(carriage.load))} / ${kg(CARRIAGE_CAPACITY)}${carriage.horseId ? '' : ' · no horse hitched'}`}
              stock={carriage.load}
              spot={onCarriage}
              onPickUp={onPickUp}
              refused={refused}
              refusedWhy={childWhy}
            />
          )}
          {boat?.load && (
            // From beside it, a ship's from its haven; its passengers count against what it
            // holds (`CONTEXT.md`: Beside a vessel, Docked).
            <TileGoods
              title={`In the ${vesselName(boat)} · ${kg(stockWeight(boat.load) + boat.passengerIds.length * PASSENGER_WEIGHT)} / ${kg(vesselCapacity(boat.kind))}`}
              stock={boat.load}
              spot={inBoat}
              onPickUp={onPickUp}
              refused={refused}
              refusedWhy={childWhy}
            />
          )}
          {storage && boat?.kind === 'ship' && storage.id === boat.dockedAt && onLoad && (
            // Straight between the haven's storage and the ship (`CONTEXT.md`: Docked).
            <>
              <TileGoods
                title="From the haven onto the ship"
                stock={storage.stock}
                spot={inStorage}
                label="Load ship"
                onPickUp={(_, goods) => onLoad(boat.id, goods, false)}
                refused={refused}
                refusedWhy={childWhy}
              />
              <TileGoods
                title="From the ship into the haven"
                stock={boat.load}
                spot={inBoat}
                label="Unload"
                onPickUp={(_, goods) => onLoad(boat.id, goods, true)}
                refused={refused}
                refusedWhy={childWhy}
              />
            </>
          )}
          {downHere.map((d) => (
            <TileGoods
              key={d.id}
              title={`Carried by ${d.name}, Down`}
              stock={d.carried}
              spot={{ kind: 'resident', residentId: d.id }}
              onPickUp={onPickUp}
              refused={refused}
              refusedWhy={childWhy}
            />
          ))}
        </section>
      )}
    </>
  )
}
