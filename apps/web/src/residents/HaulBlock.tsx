import type { HaulSetup } from './picking.js'
import { useState } from 'react'
import type { Good } from '@csp/shared-types'
import { HAUL_KEEP_FOOD } from '@csp/balance'
import { orderableGoods } from '../research/own-research.js'
import { goodLabel } from '../ui/goods-grid.js'
import { GoodIcon } from '../ui/GoodsGrid.js'
import { PanelFoot } from '../screen/CommandBar.js'
import { CustomiseButton, taskStart } from '../script/Customise.js'

/**
 * Setting up a haul route with the carriage on the resident's tile (`CONTEXT.md`: Haul route), or
 * the boat beside them (Haul route by water): which goods go from here to the other stop, which
 * come back, and how much Food stays on board for the horse or the rower, then the other stop on
 * the map.
 */
export function HaulBlock({
  adult,
  onRoute,
  byWater = false,
  ship = false,
  picking,
  onHaulTo,
}: {
  /** Grown up, so they can drive (`CONTEXT.md`: Child). */
  adult: boolean
  /** Already hauling on a route. */
  onRoute: boolean
  /** With the boat beside them, rowed between shores or havens. */
  byWater?: boolean
  /** With a ship docked at their haven, sailed between havens by its crew. */
  ship?: boolean
  /** The map is waiting for the route's other stop. */
  picking: boolean
  onHaulTo: (setup: HaulSetup) => void
}) {
  const [goods, setGoods] = useState<Good[]>([])
  const [returnGoods, setReturnGoods] = useState<Good[]>([])
  const [keepFood, setKeepFood] = useState(HAUL_KEEP_FOOD)
  // A good goes one way or the other, never both.
  const toggle = (g: Good, back: boolean) => {
    const [set, other] = back ? [setReturnGoods, setGoods] : [setGoods, setReturnGoods]
    set((now) => (now.includes(g) ? now.filter((x) => x !== g) : [...now, g]))
    other((now) => now.filter((x) => x !== g))
  }
  return (
    <section className="inspector-block" aria-label="Haul route">
      {onRoute && <span className="chip y haul-on-route">on a route</span>}
      {([false, true] as const).map((back) => (
        <div className="haul-goods" key={String(back)}>
          <span className="lb">{back ? 'Back from there' : 'To the other stop'}</span>
          <div
            className="haul-goods-grid"
            role="group"
            aria-label={back ? 'Goods back from there' : 'Goods to the other stop'}
          >
            {orderableGoods().map((g) => {
              const on = (back ? returnGoods : goods).includes(g)
              const other = (back ? goods : returnGoods).includes(g)
              return (
                <button
                  type="button"
                  className="btn sm"
                  key={g}
                  aria-pressed={on}
                  title={other ? `${goodLabel(g)} goes the other way; tap to swap it` : undefined}
                  onClick={() => toggle(g, back)}
                >
                  <GoodIcon good={g} />
                  {goodLabel(g)}
                </button>
              )
            })}
          </div>
        </div>
      ))}
      <span className="muted small">A good goes one way only.</span>
      <label className="haul-keep">
        {ship
          ? 'Food kept for the crew'
          : byWater
            ? 'Food kept for the rower'
            : 'Food kept for the horse'}
        <input
          className="amount mono"
          type="number"
          min={0}
          step={1}
          value={keepFood}
          onChange={(e) => setKeepFood(Math.max(0, Math.floor(Number(e.target.value) || 0)))}
        />
      </label>
      <PanelFoot>
        <button
          type="button"
          className="primary"
          aria-pressed={picking}
          disabled={!adult || goods.length === 0}
          onClick={() => onHaulTo({ goods, returnGoods, keepFood })}
        >
          {picking ? 'Pick a tile…' : 'Pick the other stop'}
        </button>
        <CustomiseButton
          order={taskStart('haul')}
          of="Haul route"
          disabled={!adult || goods.length === 0}
          give={() => onHaulTo({ goods, returnGoods, keepFood })}
        />
      </PanelFoot>
      {!adult ? (
        <span className="muted small">A child can’t drive.</span>
      ) : (
        goods.length === 0 && (
          <span className="muted small">Pick at least one good to take to the other stop.</span>
        )
      )}
      {ship ? (
        <p className="muted small">
          The captain moves the picked goods straight from this haven onto the ship, sails it with
          the crew to the other haven, gets off and unloads them there, brings the goods picked to
          come back, again and again until stopped; the rest of the crew stays aboard. The crew take
          meals from the ship’s Food, topped up at any haven with some.
        </p>
      ) : byWater ? (
        <p className="muted small">
          The rower loads the picked goods into the boat from this shore, rows them to the other
          stop (a shore tile or a haven, with free water beside it), gets off and unloads them,
          brings the goods picked to come back, again and again until stopped. A haven loads and
          unloads at its storage, a shore on the ground. The rower takes meals from the boat’s Food,
          topped up wherever there is some.
        </p>
      ) : (
        <p className="muted small">
          The driver loads the picked goods here, drives them to the other stop and unloads them,
          brings the goods picked to come back, again and again until stopped. A stop with a storage
          loads and unloads there, else on the ground. The horse eats from the carriage’s load; its
          Food is topped up wherever there is some.
        </p>
      )}
    </section>
  )
}
