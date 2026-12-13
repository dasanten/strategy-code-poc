import { useState, useSyncExternalStore, type RefObject } from 'react'
import { TERRAIN_SPEED } from '@csp/balance'
import { Terrain } from '../world/terrain.js'
import type { ZoomTier } from '../map/camera.js'
import { regionGroups, type RegionLook, type RegionState } from '../map/region.js'
import { MINIMAP_SIDE } from '../map/minimap.js'
import { PHONE_QUERY } from './sheet-view.js'
import { legendOpenAtStart, readoutText, rememberLegendOpen, type Hover } from '../map/legend.js'
import {
  CARAVAN_COLOR,
  NODE_COLORS,
  NODE_NAMES,
  TERRAIN_COLORS,
  TERRAIN_NAMES,
  css,
} from '../map/palette.js'
import {
  ART_STYLES,
  ART_STYLE_NAMES,
  artStyle,
  onArtStyle,
  setArtStyle,
  type ArtStyle,
} from '../map/art-style.js'
import { Icon } from '../ui/Icon.js'

/** What the map shows: the terrain, or territory over it (`CONTEXT.md`: Region map). */
export type MapMode = 'terrain' | 'region'

/**
 * The map dock, bottom right at the end of the command bar's row (ADR 0044): the minimap, the
 * map's buttons, the Legend and the readout. On a phone zoom is pinch only: the zoom buttons hide
 * and the rest sit in a row above the sheet. The legend opens over the dock, clear of the sidebar
 * and the command bar; it opens for a new realm unless the Player folded it here, and holds the
 * art style (`CONTEXT.md`: Art style).
 */
export function MapDock({
  admin,
  inCity,
  realmId,
  newRealm,
  region,
  tier,
  look,
  hover,
  loading,
  minimapOpen,
  onMinimapOpen,
  minimapRef,
  onMinimapAt,
  onZoom,
  onCentre,
  canBox,
  boxMode,
  onBoxMode,
  mode,
  onMode,
}: {
  /** The admin map: no minimap, no centring, and Territory in place of the Region map. */
  admin: boolean
  /** In a city view the crown centres on that city (`CONTEXT.md`: City view). */
  inCity: boolean
  realmId: string
  newRealm: boolean
  region: RegionState | null
  tier: ZoomTier
  look: RegionLook
  hover: Hover | null
  /** Explored terrain on screen is still on its way: the readout says so in its place. */
  loading: boolean
  minimapOpen: boolean
  onMinimapOpen: (open: boolean) => void
  minimapRef: RefObject<HTMLCanvasElement | null>
  /** Called with a spot on the minimap pressed or dragged over, in pixels from its top left. */
  onMinimapAt: (px: number, py: number) => void
  onZoom: (factor: number) => void
  onCentre: () => void
  /** Whether a drag can box residents, for the Select button. */
  canBox: boolean
  boxMode: boolean
  onBoxMode: (on: boolean) => void
  mode: MapMode
  onMode: (mode: MapMode) => void
}) {
  const style = useSyncExternalStore(onArtStyle, artStyle, artStyle)
  const [legendOpen, setLegendOpen] = useState(() =>
    // On a phone it would cover half the map.
    legendOpenAtStart(realmId, newRealm && !window.matchMedia?.(PHONE_QUERY).matches),
  )
  const toggleLegend = (open: boolean) => {
    setLegendOpen(open)
    rememberLegendOpen(realmId, open)
  }
  const minimapAt = (e: React.PointerEvent<HTMLCanvasElement>) => onMinimapAt(...minimapPoint(e))

  return (
    <div className="map-dock pn">
      {!admin && minimapOpen && (
        <div className="minimap">
          <div className="minimap-head fx">
            <span className="lb grow">Minimap</span>
            <button
              type="button"
              className="btn sm sq map-fold"
              aria-label="Fold the minimap"
              onClick={() => onMinimapOpen(false)}
            >
              –
            </button>
          </div>
          <canvas
            ref={minimapRef}
            aria-label="Minimap: click to centre the map there"
            style={{ width: MINIMAP_SIDE, height: MINIMAP_SIDE }}
            onPointerDown={(e) => {
              e.currentTarget.setPointerCapture(e.pointerId)
              minimapAt(e)
            }}
            onPointerMove={(e) => {
              if (e.currentTarget.hasPointerCapture(e.pointerId)) minimapAt(e)
            }}
          />
        </div>
      )}
      <div className="map-buttons fx">
        <button
          type="button"
          className="btn sm sq zoom"
          aria-label="Zoom in"
          onClick={() => onZoom(1.5)}
        >
          +
        </button>
        <button
          type="button"
          className="btn sm sq zoom"
          aria-label="Zoom out"
          onClick={() => onZoom(1 / 1.5)}
        >
          −
        </button>
        {!admin && (
          <button
            type="button"
            className="btn sm sq"
            aria-label={inCity ? 'Centre on the city' : 'Centre on my residents'}
            title={inCity ? 'Centre on the city' : 'Centre on my residents'}
            onClick={() => onCentre()}
          >
            <Icon name="crown" size={16} />
          </button>
        )}
        {canBox && (
          <button
            type="button"
            className="btn sm grow"
            aria-pressed={boxMode}
            title="Select: a drag boxes residents instead of panning (or hold Shift)"
            onClick={() => onBoxMode(!boxMode)}
          >
            Select
          </button>
        )}
        <button
          type="button"
          className="btn sm grow"
          aria-label={admin ? 'Territory' : 'Region map'}
          aria-pressed={mode === 'region'}
          title={
            (admin ? 'Territory' : 'Region map') +
            (mode === 'region' ? ': on at every zoom' : ': territory over the terrain')
          }
          onClick={() => onMode(mode === 'region' ? 'terrain' : 'region')}
        >
          {admin ? 'Territory' : 'Region'}
        </button>
      </div>
      <div className="map-more fx">
        <button
          type="button"
          className="btn sm grow map-legend-button"
          aria-pressed={legendOpen}
          onClick={() => toggleLegend(!legendOpen)}
        >
          Legend
        </button>
        {!admin && !minimapOpen && (
          <button
            type="button"
            className="btn sm grow minimap-button"
            onClick={() => onMinimapOpen(true)}
          >
            Minimap
          </button>
        )}
      </div>
      {loading ? (
        <div className="map-readout mono" role="status">
          Loading the map…
        </div>
      ) : (
        <div className="map-readout mono">{readoutText(hover, tier, look !== 'none')}</div>
      )}
      {/* The legend opens over the dock, clear of the sidebar and the command bar. */}
      {legendOpen && (
        <div className="map-legend-panel pn">
          <div className="hd">
            <span className="grow">Legend</span>
            <button
              type="button"
              className="btn sm sq dk map-fold"
              aria-label="Fold the legend"
              onClick={() => toggleLegend(false)}
            >
              –
            </button>
          </div>
          <div className="map-legend-body">
            {look === 'fill' ? <RegionLegend region={region} /> : <Legend />}
            <label className="art-style sec">
              <span className="lb">Art style</span>
              <select
                className="in"
                value={style}
                onChange={(e) => setArtStyle(e.target.value as ArtStyle)}
              >
                {ART_STYLES.map((s) => (
                  <option key={s} value={s}>
                    {ART_STYLE_NAMES[s]}
                  </option>
                ))}
              </select>
            </label>
          </div>
        </div>
      )}
    </div>
  )
}

/** A spot on the minimap pressed or dragged over, as pixels from its top left corner. */
function minimapPoint(e: React.PointerEvent<HTMLCanvasElement>): [number, number] {
  const box = e.currentTarget.getBoundingClientRect()
  return [
    ((e.clientX - box.left) / box.width) * MINIMAP_SIDE,
    ((e.clientY - box.top) / box.height) * MINIMAP_SIDE,
  ]
}
function Legend() {
  const terrains = [
    Terrain.Plains,
    Terrain.Forest,
    Terrain.Hills,
    Terrain.Mountain,
    Terrain.Lake,
    Terrain.Sea,
    Terrain.Road,
  ]
  const speed = (t: number) => {
    const s = (TERRAIN_SPEED as Partial<Record<number, number>>)[t]
    return s ? `${Math.round(s * 100)}% speed` : 'impassable'
  }
  return (
    <div className="map-legend">
      <div className="sec">
        <span className="lb">Terrain</span>
        <div className="map-legend-grid">
          {terrains.map((t) => (
            <div key={t}>
              <span className="swatch" style={{ background: css(TERRAIN_COLORS[t]!) }} />
              <span className="grow">{TERRAIN_NAMES[t]}</span>
              <span className="rule mono mu">{speed(t)}</span>
            </div>
          ))}
        </div>
      </div>
      <div className="sec">
        <span className="lb">Nodes</span>
        <div className="map-legend-grid">
          {(Object.keys(NODE_NAMES) as (keyof typeof NODE_NAMES)[]).map((k) => (
            <div key={k}>
              <span className="swatch diamond" style={{ background: css(NODE_COLORS[k]) }} />
              <span className="grow">{NODE_NAMES[k]}</span>
              <span className="rule mono mu">node</span>
            </div>
          ))}
        </div>
      </div>
      <div className="sec">
        <span className="lb">Traders</span>
        <div className="map-legend-grid">
          <div>
            <span className="swatch" style={{ background: css(CARAVAN_COLOR) }} />
            <span className="grow">Caravan</span>
            <span className="rule mono mu">Trade Org</span>
          </div>
          <div>
            <span className="swatch" style={{ background: css(CARAVAN_COLOR) }} />
            <span className="grow">Wandering trader</span>
            <span className="rule mono mu">Trade Org</span>
          </div>
        </div>
      </div>
    </div>
  )
}

/**
 * The Region map's legend: each colour on it, an alliance with the members holding its parts
 * (`CONTEXT.md`: Region map).
 */
function RegionLegend({ region }: { region: RegionState | null }) {
  const groups = region ? regionGroups(region) : []
  return (
    <div className="map-legend region-legend">
      <div className="sec">
        <span className="lb">Region map</span>
        {groups.length === 0 && <div className="rule mu">No territory on explored terrain yet</div>}
        {groups.map((g) => (
          <div key={g.key} className="region-legend-row">
            <span className="swatch" style={{ background: css(g.colour) }} />
            <span className="grow">
              <span className="b">{g.name}</span>
              {g.members.length > 0 && <span className="mu"> · {g.members.join(', ')}</span>}
            </span>
          </div>
        ))}
      </div>
    </div>
  )
}
