// The blocks a tile's card shows under its lines: a construction site, a carriage, a list of
// rows, renaming a horse or a city (part of `SelectionCard.tsx`).

import { Fragment, useState, type FormEvent } from 'react'
import { CITY_NAME_MAX_LENGTH, HORSE_NAME_MAX_LENGTH } from '@csp/balance'
import { nameProblem } from '@csp/lang-wasm'
import { GoodIcon, GoodsGrid } from '../../ui/GoodsGrid.js'
import { GOOD_LABELS, goodsItems } from '../../ui/goods-grid.js'
import {
  type CarriageView,
  type CardList,
  type CardRow,
  type NamedResident,
  type SiteView,
} from '../selection-view.js'
import { Meter, pct } from '../../transport/Horses.js'

export const capital = (words: string) => `${words.charAt(0).toUpperCase()}${words.slice(1)}`

/**
 * A construction site on the tile card (`SiteView`): its work done as a meter with how long is
 * left, then a row per material, its icon and name with what was delivered against what it
 * needs and a small bar. `past` for what the Player last saw.
 */
export function SiteBlock({ site, past }: { site: SiteView; past?: boolean }) {
  const { work, materials } = site
  return (
    <section
      className={`card-site${past ? ' sel-past' : ''}`}
      aria-label={site.title ?? 'Construction site'}
    >
      {site.title && (
        <div className="panel-head">
          <h3>{site.title}</h3>
        </div>
      )}
      <div className="vital card-work">
        <div className="vital-head">
          <span className="muted">Work</span>
          <span className="mono">{work.text}</span>
        </div>
        <span className="meter big" aria-label={`Work ${work.text}`}>
          <span className="ok" style={{ width: pct(work.share) }} />
        </span>
        {work.left && <span className="small muted">{capital(work.left)}</span>}
        {site.builders && <span className="small muted">Built by {site.builders.join(', ')}</span>}
      </div>
      {materials.length === 0 ? (
        <p className="muted small">Needs no materials, only work</p>
      ) : (
        <ul className="site-materials" aria-label="Materials">
          {materials.map(({ good, have, need }) => (
            <li key={good} aria-label={`${GOOD_LABELS[good]}: ${have} / ${need}`}>
              <GoodIcon good={good} />
              <span className="site-material-name">{GOOD_LABELS[good]}</span>
              <span className="mono">
                {have} / {need}
              </span>
              <span className="meter" aria-hidden="true">
                <span className={have >= need ? 'ok' : 'mid'} style={{ width: pct(have / need) }} />
              </span>
            </li>
          ))}
        </ul>
      )}
    </section>
  )
}

/**
 * A carriage on the tile card (`CarriageView`) as labelled rows: its load as a bar over its
 * goods grid, its driver, passengers and route, then its horse as a row with its meters. Names
 * of the Player's residents pick them.
 */
export function CarriageBlock({
  carriage,
  head,
  onSelectResident,
  onOpenHorse,
}: {
  carriage: CarriageView
  /** Its own heading, under a building's card. */
  head: boolean
  onSelectResident: (id: string) => void
  onOpenHorse: (id: string) => void
}) {
  const name = (r: NamedResident) =>
    r.pick ? (
      <button type="button" className="link" onClick={() => onSelectResident(r.id)}>
        {r.name}
      </button>
    ) : (
      r.name
    )
  const { load, driver, rower, crew, passengers, route } = carriage
  return (
    <section className="card-carriage" aria-label={carriage.title}>
      {head && (
        <div className="panel-head">
          <h3>{carriage.title}</h3>
        </div>
      )}
      <div className="vital card-load">
        <div className="vital-head">
          <span className="muted">Load</span>
          <span className="mono">{load.text}</span>
        </div>
        {load.share !== undefined && (
          <span className="meter big" aria-label={`Load ${pct(load.share)}`}>
            <span className="ok" style={{ width: pct(load.share) }} />
          </span>
        )}
      </div>
      {carriage.goods && (
        <GoodsGrid label="Load" items={goodsItems(carriage.goods)} empty="Empty" />
      )}
      <dl className="card-rows">
        {driver && (
          <>
            <dt>Driver</dt>
            <dd>{name(driver)}</dd>
          </>
        )}
        {rower && (
          <>
            <dt>Rower</dt>
            <dd>{name(rower)}</dd>
          </>
        )}
        {crew && (
          <>
            <dt>Crew</dt>
            <dd>
              {crew.residents.map((p, j) => (
                <Fragment key={p.id}>
                  {j > 0 && ', '}
                  {name(p)}
                </Fragment>
              ))}
              {crew.residents.length > 0 && ' '}
              <span className="muted">· {crew.sail}</span>
            </dd>
          </>
        )}
        {passengers && (
          <>
            <dt>Passengers</dt>
            <dd>
              {passengers.residents.map((p, j) => (
                <Fragment key={p.id}>
                  {j > 0 && ', '}
                  {name(p)}
                </Fragment>
              ))}{' '}
              <span className="muted">· {passengers.weight}</span>
            </dd>
          </>
        )}
        {route && (
          <>
            <dt>Route</dt>
            <dd>
              {route.stops}
              <small className="muted">{route.leg}</small>
            </dd>
          </>
        )}
        {carriage.noHorse && (
          <>
            <dt>Horse</dt>
            <dd>{carriage.noHorse}</dd>
          </>
        )}
      </dl>
      {carriage.horse && (
        <CardListBlock list={carriage.horse} onOpen={(row) => onOpenHorse(row.id)} />
      )}
    </section>
  )
}

/**
 * A list on the tile card (`CardList`): its title with the count on the right, a heading over the
 * meters, then its rows. A row the Player can open is a button. An inventory shows as the goods
 * grid instead of rows (`CONTEXT.md`: Goods on cards). `past` for what the Player last saw.
 */
export function CardListBlock({
  list,
  past,
  onOpen,
}: {
  list: CardList
  past?: boolean
  onOpen: (row: CardRow) => void
}) {
  const amounts = list.rows.some((row) => row.amount)
  const columns = `minmax(0, 1fr)${' 56px'.repeat(list.meters.length)}${amounts ? ' auto' : ''}`
  return (
    <section className={`card-list${past ? ' sel-past' : ''}`} aria-label={list.title}>
      <div className="panel-head">
        <h3>{list.title}</h3>
        <span className="small muted">{list.count}</span>
      </div>
      {list.goods && (
        <GoodsGrid label={list.title} items={goodsItems(list.goods)} empty={list.empty} />
      )}
      {list.note && <p className="muted small">{list.note}</p>}
      {!list.goods && list.rows.length === 0 && list.empty && (
        <p className="muted small">{list.empty}</p>
      )}
      {list.rows.length > 0 && list.meters.length > 0 && (
        <div
          className="card-list-row heading"
          style={{ gridTemplateColumns: columns }}
          aria-hidden="true"
        >
          <span />
          {list.meters.map((m) => (
            <span key={m}>{m}</span>
          ))}
        </div>
      )}
      {list.rows.map((row) => {
        const cells = (
          <>
            <span className="card-list-name">
              <span>{row.name}</span>
              {row.detail && <small className="muted">{row.detail}</small>}
            </span>
            {list.meters.map((m, i) => (
              <Meter key={m} label={m} share={row.shares?.[i]} />
            ))}
            {row.amount && (
              <span className="card-list-amount">
                <GoodIcon good={row.amount.good} />
                <span className="mono">{row.amount.text}</span>
              </span>
            )}
          </>
        )
        const style = { gridTemplateColumns: columns }
        const says = row.amount ? `${row.detail} ${row.amount.text}, ` : ''
        return row.opens ? (
          <button
            type="button"
            key={row.id}
            className="card-list-row"
            style={style}
            aria-label={`${row.name}: ${says}${row.opens === 'horse' ? 'show in the Horses tab' : 'open their card'}`}
            onClick={() => onOpen(row)}
          >
            {cells}
          </button>
        ) : (
          <div key={row.id} className="card-list-row" style={style}>
            {cells}
          </div>
        )
      })}
    </section>
  )
}

/**
 * Renaming a horse (`CONTEXT.md`): a new name for one of the Player's horses on the card, picked
 * from a list when there are several. Free and at once, like renaming a resident.
 */
export function HorseRenameBlock({
  horses,
  onRename,
}: {
  horses: { id: string; name: string }[]
  onRename: (horseId: string, name: string) => void
}) {
  const [horseId, setHorseId] = useState(horses[0]!.id)
  const picked = horses.find((h) => h.id === horseId) ?? horses[0]!
  const [value, setValue] = useState(picked.name)
  const problem = nameProblem(value, HORSE_NAME_MAX_LENGTH)
  function submit(e: FormEvent) {
    e.preventDefault()
    if (problem) return
    onRename(picked.id, value.trim())
  }
  return (
    <section className="inspector-block" aria-label="Rename a horse">
      <div className="panel-head">
        <h3>Rename {horses.length === 1 ? picked.name : 'a horse'}</h3>
        <span className="small muted">free, at once</span>
      </div>
      <form onSubmit={submit}>
        {horses.length > 1 && (
          <div className="order-buttons">
            <select
              aria-label="Horse"
              value={picked.id}
              onChange={(e) => {
                const h = horses.find((x) => x.id === e.target.value)
                if (!h) return
                setHorseId(h.id)
                setValue(h.name)
              }}
            >
              {horses.map((h) => (
                <option key={h.id} value={h.id}>
                  {h.name}
                </option>
              ))}
            </select>
          </div>
        )}
        <div className="order-buttons">
          <input
            value={value}
            maxLength={HORSE_NAME_MAX_LENGTH}
            aria-label="New name"
            onChange={(e) => setValue(e.target.value)}
          />
        </div>
        {problem && <p className="small muted">{problem}</p>}
        <div className="order-buttons">
          <button type="submit" className="primary" disabled={!!problem}>
            Rename
          </button>
        </div>
      </form>
    </section>
  )
}

/**
 * Renaming a city (`CONTEXT.md`): a new name for a city of the Player's realm. Others learn it
 * only when they see the city again.
 */
export function CityRenameBlock({
  name,
  onRename,
}: {
  name: string
  onRename: (name: string) => void
}) {
  const [value, setValue] = useState(name)
  const problem = nameProblem(value, CITY_NAME_MAX_LENGTH)
  function submit(e: FormEvent) {
    e.preventDefault()
    if (problem) return
    onRename(value.trim())
  }
  return (
    <section className="inspector-block" aria-label="Rename the city">
      <div className="panel-head">
        <h3>Rename the city</h3>
        <span className="small muted">free, at once</span>
      </div>
      <form onSubmit={submit}>
        <div className="order-buttons">
          <input
            value={value}
            maxLength={CITY_NAME_MAX_LENGTH}
            aria-label="New city name"
            onChange={(e) => setValue(e.target.value)}
            required
          />
        </div>
        <p className="small muted">
          Others go on knowing it by its old name until they see it again.
        </p>
        <div className="order-buttons">
          <button type="submit" className="primary" disabled={!!problem}>
            Rename
          </button>
        </div>
      </form>
    </section>
  )
}
