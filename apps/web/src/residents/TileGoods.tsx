import type { Stock, GoodsSpot, Good } from '@csp/shared-types'
import { goodsIn } from './resident-labels.js'
import { useState } from 'react'
import { GOOD_LABELS, goodsAmount } from '../ui/goods-grid.js'
import { GoodIcon } from '../ui/GoodsGrid.js'

/** Goods at one spot on the resident's tile, each with a button to pick it up. */
export function TileGoods({
  title,
  stock,
  spot,
  onPickUp,
  refused,
  refusedWhy,
  label = 'Pick up',
}: {
  title: string
  stock: Stock | undefined
  spot: GoodsSpot
  onPickUp: (from: GoodsSpot, goods: Stock) => void
  /** The button's label: "Pick up", or what else takes them. */
  label?: string
  /** Whether the resident may not pick up this good, as a child anything but Food. */
  refused: (good: Good) => boolean
  /** Why a refused good's buttons are greyed, said under them. */
  refusedWhy?: string
}) {
  const goods = goodsIn(stock)
  return (
    <div className="goods-spot">
      <span className="b">{title}</span>
      {goods.length === 0 && <span className="muted small">Nothing.</span>}
      <GoodsPick
        label={title}
        goods={goods}
        byDefault={(_, units) => units}
        refused={refused}
        refusedWhy={refusedWhy}
        actions={() => [{ label, spot }]}
        onAct={onPickUp}
      />
    </div>
  )
}

/**
 * An inventory in an order's panel as a goods grid (`CONTEXT.md`: Goods on cards): a cell per
 * good with its icon and amount, its name on hover. The good tapped (the first until one is) gets
 * a line under the grid with an amount and the buttons that act on that many: `byDefault` until
 * the Player types an exact amount, which is honoured as typed (`CONTEXT.md`: Own food).
 */
export function GoodsPick({
  label,
  goods,
  byDefault,
  refused,
  refusedWhy,
  actions,
  onAct,
}: {
  /** What the inventory is, for screen readers. */
  label: string
  goods: readonly (readonly [Good, number])[]
  byDefault: (good: Good, units: number) => number
  /** Whether the resident may not handle this good, as a child anything but Food. */
  refused: (good: Good) => boolean
  /** Why a refused good's buttons are greyed, said under them. */
  refusedWhy?: string
  actions: (good: Good) => { label: string; spot: GoodsSpot }[]
  onAct: (spot: GoodsSpot, goods: Stock) => void
}) {
  const [picked, setPicked] = useState<Good>()
  const [typed, setTyped] = useState<number>()
  // A good picked may have gone since; the first stands in for it.
  const entry = goods.find(([g]) => g === picked) ?? goods[0]
  if (!entry) return null
  const [good, units] = entry
  const amount = Math.min(typed ?? byDefault(good, units), units)
  const disabled = refused(good)
  return (
    <div className="goods-pick">
      <ul className="goods-grid" aria-label={label}>
        {goods.map(([g, n]) => (
          <li key={g}>
            <button
              type="button"
              className="btn sm goods-pick-cell"
              aria-pressed={g === good}
              aria-label={`${GOOD_LABELS[g]}: ${goodsAmount(n)}`}
              title={GOOD_LABELS[g]}
              onClick={() => {
                setPicked(g)
                setTyped(undefined)
              }}
            >
              <GoodIcon good={g} />
              <span className="mono">{goodsAmount(n)}</span>
            </button>
          </li>
        ))}
      </ul>
      <div className="goods-pick-line well">
        <GoodIcon good={good} />
        <span className="grow">
          <strong>{GOOD_LABELS[good]}</strong> · {goodsAmount(units)}
        </span>
        <input
          className="amount mono"
          type="number"
          min={0}
          max={units}
          step={1}
          aria-label={`${GOOD_LABELS[good]} amount`}
          value={amount}
          disabled={disabled}
          onChange={(e) => setTyped(Math.max(0, Math.floor(Number(e.target.value) || 0)))}
        />
        {actions(good).map(({ label: act, spot }) => (
          <button
            key={act}
            type="button"
            className="btn sm"
            disabled={disabled || amount === 0}
            onClick={() => {
              onAct(spot, { [good]: amount })
              setTyped(undefined)
            }}
          >
            {act}
          </button>
        ))}
      </div>
      {disabled && refusedWhy && <span className="muted small">{refusedWhy}</span>}
    </div>
  )
}
