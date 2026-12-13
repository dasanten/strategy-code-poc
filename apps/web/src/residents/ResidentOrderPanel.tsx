import type { ActionId } from '../screen/selection-view.js'
import { canWork } from '@csp/lang-wasm'
import { RunScript } from './script-blocks.js'
import { type OnSite, WorkBlock, SiteBlock, TearDownBlock, TeachBlock } from './site-blocks.js'
import { FeedBlock } from '../screen/SelectionCard.js'
import { HaulBlock } from './HaulBlock.js'
import { PanelFoot } from '../screen/CommandBar.js'
import { BuildMenu } from '../building/BuildMenu.js'
import { HitchBlock, BreedBlock } from './horse-blocks.js'
import { PairBlock, RelocateBlock, RenameBlock } from './resident-blocks.js'
import { AttackBlock, WallsBlock } from './fight-blocks.js'
import type { ComponentProps } from 'react'
import type { ResidentCardProps } from './resident-card-props.js'
import { ResidentGoods } from './ResidentGoods.js'
import { FetchBlock } from './FetchBlock.js'

/**
 * The panel of the order open on a resident card (`ResidentCard`), above the command bar or on a
 * phone under its order (`CommandBar`).
 */
export function ResidentOrderPanel({
  card,
  shown,
  setPanel,
  toFeedNear,
  downHere,
}: {
  card: ResidentCardProps
  shown: ActionId
  setPanel: (panel: ActionId | undefined) => void
  /** Who they can Feed next to them, residents Down and horses (`FeedBlock`). */
  toFeedNear: ComponentProps<typeof FeedBlock>['targets']
  /** Anyone Down on their tile carrying goods (`ResidentGoods`). */
  downHere: ComponentProps<typeof ResidentGoods>['downHere']
}) {
  const {
    resident: r,
    tick,
    picking,
    building,
    road,
    terrain,
    carriageSite,
    node,
    onBuild,
    onBuildElsewhere,
    fetchFrom,
    onFetch,
    buildProblem,
    workers,
    holders,
    realmId,
    onWork,
    onGather,
    onTeach,
    onTearDown,
    horses,
    onBreed,
    residents,
    onPair,
    others,
    mapSize,
    onAttack,
    onFeed,
    walls,
    onClimb,
    carriage,
    onHaulTo,
    boatToBoard,
    boatToRow,
    onBoard,
    toHitch,
    onHitch,
    scripts,
    onRunScript,
    makeLeader,
    leaderName,
    onMakeLeader,
    heirName,
    onNameHeir,
    onClearHeir,
    relocate,
    onRelocate,
    rename,
    onRename,
  } = card
  const child = !canWork(r, tick)
  const at: OnSite = { residents, mapSize }
  return (
    <div className="sel-panel">
      {shown === 'haul' && (carriage || boatToRow) && (
        <HaulBlock
          adult={!child}
          onRoute={r.order?.kind === 'haul' || r.order?.kind === 'haulByWater'}
          byWater={!carriage}
          ship={!carriage && !!boatToRow?.ship}
          picking={picking === 'haul'}
          onHaulTo={onHaulTo}
        />
      )}
      {shown === 'work' && (
        <WorkBlock
          resident={r}
          tick={tick}
          building={building}
          node={node}
          workers={workers}
          holders={holders}
          realmId={realmId}
          onWork={onWork}
        />
      )}
      {shown === 'gather' && (
        // Gather's own form picks the good (`CONTEXT.md`: Gather): the panel says what it does and
        // opens that form.
        <section className="inspector-block" aria-label="Gather">
          <p className="small">
            Wood or Food from a Forest tile, Stone from a Hills tile, by hand: they walk to the
            nearest tile that gives it and isn’t picked over, and gather until their hands are full.
          </p>
          <p className="muted small">The form picks the good and where the load goes.</p>
          <PanelFoot>
            <button
              type="button"
              className="primary"
              onClick={() => {
                setPanel(undefined)
                onGather()
              }}
            >
              Gather…
            </button>
          </PanelFoot>
        </section>
      )}
      {shown === 'build' && (
        <>
          {[building, carriageSite, road].map(
            (site) =>
              site?.site && (
                <SiteBlock
                  key={site.id}
                  resident={r}
                  tick={tick}
                  site={site}
                  terrain={terrain}
                  at={at}
                  onBuild={onBuild}
                />
              ),
          )}
          <section className="inspector-block" aria-label="Build">
            <BuildMenu
              key={r.id}
              node={node}
              terrain={terrain}
              buildProblem={buildProblem ?? (() => undefined)}
              blocked={!canWork(r, tick)}
              onBuild={onBuild}
              {...(onBuildElsewhere
                ? {
                    onPickPlace: (kind, material) => {
                      setPanel(undefined)
                      onBuildElsewhere(kind, material)
                    },
                  }
                : {})}
            />
          </section>
        </>
      )}
      {shown === 'tearDown' && (
        <>
          <TearDownBlock
            resident={r}
            tick={tick}
            building={building}
            at={at}
            onTearDown={onTearDown}
          />
          <TearDownBlock
            resident={r}
            tick={tick}
            building={carriageSite}
            at={at}
            onTearDown={onTearDown}
          />
          <TearDownBlock
            resident={r}
            tick={tick}
            building={road}
            at={{ ...at, terrain }}
            onTearDown={onTearDown}
          />
        </>
      )}
      {shown === 'teach' && building && (
        <TeachBlock
          resident={r}
          ground={building}
          residents={residents}
          mapSize={mapSize}
          onTeach={(subject) => onTeach(building.id, subject)}
        />
      )}
      {shown === 'board' && boatToBoard && (
        <section className="inspector-block" aria-label="Board ship">
          <p className="muted small">
            Crew sail the ship and take no room; a passenger rides along and counts against its
            load.
          </p>
          <PanelFoot>
            <button
              type="button"
              className="primary"
              disabled={child}
              title={child ? 'children can’t crew a ship' : undefined}
              onClick={() => onBoard(boatToBoard.id, true)}
            >
              As crew
            </button>
            <button type="button" onClick={() => onBoard(boatToBoard.id, false)}>
              As passenger
            </button>
          </PanelFoot>
          {child && <p className="muted small">A child can’t crew a ship.</p>}
        </section>
      )}
      {shown === 'hitch' && toHitch && (
        <HitchBlock
          key={r.id}
          horses={toHitch.horses}
          tick={tick}
          onHitch={(horseId) => onHitch(toHitch.carriageId, horseId)}
        />
      )}
      {shown === 'breed' && building && (
        <BreedBlock
          resident={r}
          tick={tick}
          stable={building}
          horses={horses}
          realmId={realmId}
          onBreed={onBreed}
        />
      )}
      {shown === 'goods' && <ResidentGoods card={card} downHere={downHere} />}
      {shown === 'fetch' && fetchFrom && onFetch && (
        <FetchBlock
          choices={fetchFrom}
          onFetch={(storageId, good) => {
            setPanel(undefined)
            onFetch(storageId, good)
          }}
        />
      )}
      {shown === 'pair' && (
        <PairBlock resident={r} tick={tick} residents={residents} onPair={onPair} />
      )}
      {shown === 'feed' && onFeed && (
        <FeedBlock
          titled={false}
          targets={toFeedNear}
          food={r.carried.food ?? 0}
          onFeed={(targetId, units) => {
            setPanel(undefined)
            onFeed(targetId, units)
          }}
        />
      )}
      {shown === 'attack' && (
        <AttackBlock
          resident={r}
          others={others}
          walls={walls}
          mapSize={mapSize}
          onAttack={onAttack}
        />
      )}
      {shown === 'walls' && (
        <WallsBlock
          resident={r}
          walls={walls}
          mapSize={mapSize}
          onBreak={onAttack}
          onClimb={onClimb}
        />
      )}
      {shown === 'script' && (
        <section className="inspector-block" aria-label="Run script">
          <RunScript
            script={r.script}
            scripts={scripts}
            onRunScript={onRunScript}
            of={r.id}
            customisable
          />
        </section>
      )}
      {shown === 'relocate' && relocate && onRelocate && (
        <RelocateBlock
          resident={r}
          choices={relocate.choices}
          onRelocate={(cityId) => {
            setPanel(undefined)
            onRelocate(cityId)
          }}
        />
      )}
      {shown === 'makeLeader' && makeLeader && (
        <section className="inspector-block" aria-label="Make Leader">
          {makeLeader.heir && (
            <div className="panel-head">
              <h3>Make Leader</h3>
            </div>
          )}
          <p className="small">
            Hand your realm to {r.name}? {leaderName ?? 'Your Leader'} stays on as an ordinary
            resident.
          </p>
          <PanelFoot>
            <button
              type="button"
              className="btn gold"
              disabled={!!makeLeader.problem}
              onClick={() => {
                setPanel(undefined)
                onMakeLeader()
              }}
            >
              Make {r.name} Leader
            </button>
            <button type="button" onClick={() => setPanel(undefined)}>
              Cancel
            </button>
          </PanelFoot>
          {makeLeader.problem && <p className="muted small">{makeLeader.problem}.</p>}
        </section>
      )}
      {shown === 'makeLeader' && makeLeader?.heir && (
        <section className="inspector-block" aria-label="Heir">
          <div className="panel-head">
            <h3>Heir</h3>
          </div>
          {makeLeader.heir.named ? (
            <>
              <p className="small">{r.name} is your realm’s heir.</p>
              <PanelFoot>
                <button
                  type="button"
                  onClick={() => {
                    setPanel(undefined)
                    onClearHeir?.()
                  }}
                >
                  Clear heir
                </button>
              </PanelFoot>
            </>
          ) : (
            <>
              <p className="small">
                Name {r.name} your realm’s heir, to carry it on
                {heirName ? ` in place of ${heirName}` : ''}? Free and at once, from anywhere.
              </p>
              <PanelFoot>
                <button
                  type="button"
                  className="primary"
                  disabled={!!makeLeader.heir.problem}
                  onClick={() => {
                    setPanel(undefined)
                    onNameHeir?.()
                  }}
                >
                  Name {r.name} heir
                </button>
              </PanelFoot>
              {makeLeader.heir.problem && <p className="muted small">{makeLeader.heir.problem}.</p>}
            </>
          )}
        </section>
      )}
      {shown === 'rename' && rename && (
        <RenameBlock
          // Starts again from the new name once the rename comes back.
          key={r.name}
          resident={r}
          needsRealmName={rename.needsRealmName}
          onRename={(name, realmName) => {
            setPanel(undefined)
            onRename(name, realmName)
          }}
        />
      )}
    </div>
  )
}
