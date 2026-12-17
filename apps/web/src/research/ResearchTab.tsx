import { useState } from 'react'
import { TICKS_PER_GAME_DAY } from '@csp/balance'
import type { Building, City, ResearchCard, Topic } from '@csp/shared-types'
import { CreativeSaid, useCreativeAct } from '../creative/CreativeSection.js'
import { GoodIcon } from '../ui/GoodsGrid.js'
import { GOOD_LABELS } from '../ui/goods-grid.js'
import { PanelHead } from '../ui/panel-head.js'
import {
  academyFor,
  academyOption,
  academyPlaces,
  gainText,
  knownCount,
  realmHolds,
  rowStatus,
  scholarDaysText,
  sendProblem,
  topicCard,
  topicTree,
  type AcademyPlace,
  type TopicRow,
} from './research-screen.js'
import { topicLabel } from './research-view.js'

/** What the Research tab needs of the world. */
export interface ResearchTabProps {
  card: ResearchCard
  realmId: string
  buildings: readonly Building[]
  lastSeen: readonly Building[]
  /** The cities the Player knows, in sight or last seen. */
  cities: readonly Pick<City, 'id' | 'name' | 'realmId'>[]
  /** An admin on a creative server: the card offers "Know this topic" (ADR 0043). */
  creative: boolean
  /** Starts the realm order Research at the Academy, the topic picked: then its who-list. */
  onSend: (academyId: string, topic: Topic) => void
  /** Opens the Build menu, for an Academy. */
  onBuild: () => void
  /** Centres the map on a place. */
  onShow: (place: { x: number; y: number }) => void
}

/**
 * The Research tab (`docs/context/research.md`; T135.3): the whole topic tree, each topic known,
 * being researched (where, how far), open or not open yet; and the card of the topic picked, from
 * which the Player sends scholars to an Academy. Only the realm's own research.
 */
export function ResearchTab(props: ResearchTabProps) {
  const { card, onSend } = props
  const places = academyPlaces(card, [...props.buildings, ...props.lastSeen], props.cities)
  const tree = topicTree(card, places)
  const [picked, setPicked] = useState<Topic>()
  return (
    <section className="research" aria-label="Research topics">
      <PanelHead title="Research">{knownCount(card)}</PanelHead>
      {places.length === 0 && (
        <div className="sec research-none">
          <p className="mu">
            No Academy yet: scholars research at one. Build an Academy to begin.
          </p>
          <div className="fx">
            <button type="button" className="primary" onClick={props.onBuild}>
              Build an Academy
            </button>
          </div>
        </div>
      )}
      <ol className="research-tree" aria-label="Topic tree">
        {tree.map((s) => (
          <li key={s.step} className="research-step">
            <div className="rw grp lb">{s.step === 1 ? 'Needs nothing' : `Step ${s.step}`}</div>
            <ul aria-label={`Step ${s.step}`}>
              {s.rows.map((row) => (
                <li key={row.topic}>
                  <TopicRowButton
                    row={row}
                    picked={picked === row.topic}
                    onPick={() => setPicked(picked === row.topic ? undefined : row.topic)}
                  />
                  {picked === row.topic && (
                    <TopicCardView
                      {...props}
                      places={places}
                      topic={row.topic}
                      onSend={onSend}
                    />
                  )}
                </li>
              ))}
            </ul>
          </li>
        ))}
      </ol>
    </section>
  )
}

const STATE_CHIP = { known: 'g', researching: 'y', open: 'bl', locked: 'd' } as const
const STATE_WORD = { known: 'Known', researching: 'Researching', open: 'Open', locked: 'Not open' }

function TopicRowButton({
  row,
  picked,
  onPick,
}: {
  row: TopicRow
  picked: boolean
  onPick: () => void
}) {
  return (
    <button
      type="button"
      className={`rw research-row research-${row.state}${picked ? ' sel' : ''}`}
      aria-expanded={picked}
      aria-label={`${row.label}: ${rowStatus(row)}`}
      onClick={onPick}
    >
      <span className={`chip ${STATE_CHIP[row.state]}`} aria-hidden="true">
        {STATE_WORD[row.state]}
      </span>
      <span className="grow research-name">
        <b>{row.label}</b>
        <span className="small mu">{rowStatus(row)}</span>
      </span>
      {row.share !== undefined && row.state !== 'known' && (
        <span className="mt research-meter" aria-hidden="true">
          <i style={{ width: `${Math.floor(row.share * 100)}%` }} />
        </span>
      )}
    </button>
  )
}

function TopicCardView(
  props: ResearchTabProps & { places: AcademyPlace[]; topic: Topic },
) {
  const { card, places, topic, realmId } = props
  const held = realmHolds(
    { buildings: props.buildings, lastSeen: props.lastSeen, cities: props.cities },
    realmId,
  )
  const c = topicCard(card, places, topic, held, TICKS_PER_GAME_DAY)
  const first = academyFor(card, places, topic)
  const [academyId, setAcademyId] = useState(first?.id)
  const at = places.find((p) => p.id === academyId) ?? first
  const problem = sendProblem(card, places, topic, at?.id)
  const switches = at && card.academies[at.id]?.topic && card.academies[at.id]?.topic !== topic
  return (
    <div className="well research-card" role="region" aria-label={`${c.row.label} card`}>
      <p className="b">{c.gives}</p>
      {c.needs.length > 0 && (
        <p className="small">
          Needs{' '}
          {c.needs.map((n, i) => (
            <span key={n.topic} className={n.known ? 'ok' : 'bad'}>
              {i > 0 && ', '}
              {topicLabel(n.topic)} {n.known ? '(known)' : '(not known)'}
            </span>
          ))}
        </p>
      )}
      {c.row.state === 'known' ? (
        <p className="small ok">Your realm knows it, in each of its cities, for good.</p>
      ) : (
        <>
          <p className="small">
            {c.nextGain !== undefined ? (
              <>
                {c.row.level > 0 ? `Level ${c.row.level} known (${gainText(c.gainNow ?? 0)}). ` : ''}
                Next: {c.nextLabel}, {gainText(c.nextGain)}.
              </>
            ) : (
              <>Researched once.</>
            )}
            {c.scholarDays !== undefined && <> About {scholarDaysText(c.scholarDays)} of work.</>}
          </p>
          <table className="tb research-takes" aria-label="What it takes">
            <thead>
              <tr>
                <th>Takes</th>
                <th className="n">Level</th>
                <th className="n">Still</th>
                <th className="n">Held</th>
              </tr>
            </thead>
            <tbody>
              {c.takes.map((t) => (
                <tr key={t.good} className={t.held < t.left ? 'bad' : undefined}>
                  <td>
                    <span className="fx">
                      <GoodIcon good={t.good} /> {GOOD_LABELS[t.good]}
                    </span>
                  </td>
                  <td className="n mono">{t.takes}</td>
                  <td className="n mono">{t.left}</td>
                  <td className="n mono">{t.held}</td>
                </tr>
              ))}
            </tbody>
          </table>
          <p className="small mu">Carried to the Academy and used up as the scholars work.</p>
          {places.length > 0 && (
            <div className="col research-send">
              {places.length > 1 && (
                <select
                  aria-label="Academy"
                  value={at?.id}
                  onChange={(e) => setAcademyId(e.target.value)}
                >
                  {places.map((p) => (
                    <option key={p.id} value={p.id}>
                      {academyOption(card, p)}
                    </option>
                  ))}
                </select>
              )}
              <div className="fx">
                <button
                  type="button"
                  className="primary"
                  disabled={!!problem || !at}
                  onClick={() => at && props.onSend(at.id, topic)}
                >
                  Send scholars
                </button>
                {at && (
                  <button type="button" onClick={() => props.onShow(at)}>
                    Show {at.name}
                  </button>
                )}
              </div>
              {problem ? (
                <p className="small mu">{problem}.</p>
              ) : switches ? (
                <p className="small mu">
                  {at.name} switches from {topicLabel(card.academies[at.id]!.topic!)}: its progress
                  is kept.
                </p>
              ) : null}
            </div>
          )}
        </>
      )}
      {props.creative && <KnowTopic realmId={realmId} topic={topic} known={c.row.state === 'known'} />}
    </div>
  )
}

/** The creative action "Know this topic" (ADR 0043): the realm knows it now, with its needs. */
function KnowTopic({ realmId, topic, known }: { realmId: string; topic: Topic; known: boolean }) {
  const { busy, said, act } = useCreativeAct()
  return (
    <section className="card-creative" aria-label="Creative">
      <h3 title="Creative mode: for testing, never play">Creative</h3>
      <div className="fx">
        <button
          type="button"
          disabled={busy || known}
          onClick={() => act({ action: 'knowTopic', knower: realmId, topic })}
        >
          Know this topic
        </button>
      </div>
      <CreativeSaid said={said} />
    </section>
  )
}
