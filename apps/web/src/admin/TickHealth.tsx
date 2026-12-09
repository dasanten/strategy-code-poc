import { useEffect, useState } from 'react'
import type { Percentiles, WindowStats } from '@csp/shared-types'
import { api } from '../world/api.js'
import {
  TICK_HEALTH_POLL_MS,
  formatMs,
  phasesSlowestFirst,
  pollTickHealth,
  type TickHealthState,
} from './tick-health.js'

/**
 * The admin panel's Tick health tab (ADR 0004): how long the live world's ticks took in the last
 * minute and the last hour, as the server keeps them. Fetched when the tab opens and every 10 s
 * while it stays open.
 */
export function TickHealthPanel() {
  const [state, setState] = useState<TickHealthState>({})
  useEffect(() => pollTickHealth(() => api.tickHealth(), setState), [])
  return <TickHealthView {...state} />
}

/** The tick health as shown, from the last answer, when it came and the last failure. */
export function TickHealthView({ health, fetchedAt, error }: TickHealthState) {
  return (
    <section className="pn admin-panel tick-health" aria-label="Tick health">
      <h2 className="hd">Tick health</h2>
      <div className="sec">
        <p className="mu">
          {fetchedAt === undefined
            ? 'Not fetched yet.'
            : `Fetched at ${new Date(fetchedAt).toLocaleTimeString('en-GB')}.`}{' '}
          Fetched again every {TICK_HEALTH_POLL_MS / 1000} s while this tab is open.
          {health && ` A phase whose p95 is over ${formatMs(health.slowTickMs)} is marked slow.`}
        </p>
        {error && (
          <p role="alert" className="error">
            {`Could not fetch the tick health: ${error}`}
          </p>
        )}
      </div>
      {health && (
        <>
          <div className="sec">
            <TickWindow title="Last minute" stats={health.lastMinute} slowMs={health.slowTickMs} />
          </div>
          <div className="sec">
            <TickWindow title="Last hour" stats={health.lastHour} slowMs={health.slowTickMs} />
          </div>
        </>
      )}
    </section>
  )
}

/** One window: the tick, the residents, the script runs and the cities (watched; awake, measuring a day and able to rest), then the phases slowest first. */
function TickWindow({
  title,
  stats,
  slowMs,
}: {
  title: string
  stats: WindowStats
  slowMs: number
}) {
  const count = (n: number) => String(n)
  return (
    <div className="tick-health-window" aria-label={title}>
      <div className="fx wrap">
        <h3>{title}</h3>
        <span className="mu">{`${stats.ticks} ${stats.ticks === 1 ? 'tick' : 'ticks'}, ${stats.slow} slow`}</span>
      </div>
      {stats.ticks > 0 && (
        <>
          <table className="tb">
            <thead>
              <tr>
                <th />
                <th>p50</th>
                <th>p95</th>
                <th>max</th>
              </tr>
            </thead>
            <tbody>
              <Row name="Tick" p={stats.durationMs} show={formatMs} />
              <Row name="Residents" p={stats.residents} show={count} />
              <Row name="Script runs" p={stats.scriptRuns} show={count} />
              <Row name="Watched cities" p={stats.watchedCities} show={count} />
              <Row name="Awake cities" p={stats.awakeCities} show={count} />
              <Row name="Measuring cities" p={stats.measuringCities} show={count} />
              <Row name="Cities able to rest" p={stats.citiesAbleToRest} show={count} />
            </tbody>
          </table>
          <table className="tb" aria-label={`Phases, ${title.toLowerCase()}`}>
            <thead>
              <tr>
                <th>Phase</th>
                <th>p50</th>
                <th>p95</th>
              </tr>
            </thead>
            <tbody>
              {phasesSlowestFirst(stats).map(([phase, p]) => {
                const slow = p.p95 > slowMs
                return (
                  <tr key={phase} className={slow ? 'slow' : undefined}>
                    <th>{slow ? `${phase} (slow)` : phase}</th>
                    <td>{formatMs(p.p50)}</td>
                    <td>{formatMs(p.p95)}</td>
                  </tr>
                )
              })}
            </tbody>
          </table>
        </>
      )}
    </div>
  )
}

function Row({ name, p, show }: { name: string; p: Percentiles; show: (n: number) => string }) {
  return (
    <tr>
      <th>{name}</th>
      <td>{show(p.p50)}</td>
      <td>{show(p.p95)}</td>
      <td>{show(p.max)}</td>
    </tr>
  )
}
