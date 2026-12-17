import {
  ACADEMY_MAX_SCHOLARS,
  BOOK_WEIGHT,
  FOOTPRINT,
  LEVEL_COST_GROWTH,
  LEVEL_GAIN_SHRINK,
  SCHOLARSHIP_LIMIT,
  SKILL_MAX,
} from '@csp/balance'
import { goods } from './names.js'
import { Table } from './parts.js'
import { buildCosts, duration, num, pct } from './wiki-view.js'
import { TOPICS, TOPIC_NAMES, isImprovement, topicLabel } from '../research/research-view.js'

/** Research (`docs/context/research.md`): Academies, scholars, topics and their cost. */
export function ResearchSection() {
  const academy = buildCosts().find((b) => b.kind === 'academy')!
  return (
    <>
      <p>
        A realm <b>researches topics</b>: a finished topic is known by the whole realm, in each of
        its cities, for good. An heir keeps what the realm knows; a realm new after a Leader death
        with no heir knows nothing yet. What a topic needs and gives is the same for everyone.
      </p>
      <p>
        Scholars research at an <b>Academy</b>, a {num(FOOTPRINT.academy)} ×{' '}
        {num(FOOTPRINT.academy)} building off resource nodes, built from {goods(academy.materials)}{' '}
        and {duration(academy.buildTicks)} of one average resident's work. An Academy works on one
        topic at a time, with at most {num(ACADEMY_MAX_SCHOLARS)} scholars; a realm researches as
        many topics at once as it has Academies at work, but never one topic in two of them.
      </p>
      <p>
        <b>Research:</b> a grown resident standing on a finished Academy researches there with the
        Research task: <i>Research</i> on the Academy's card, a Research step in a queue, or a
        script's <code>research("mining")</code>. Naming a topic sets the Academy's topic for all
        its scholars; without one they research the topic it has, and with none they wait and say
        so. A scholar makes no goods meanwhile. Like a workplace an Academy has no owner: it
        researches for the realm whose scholars are at it, and another realm's residents can't join
        them there.
      </p>
      <p>
        <b>The tree:</b> a topic can need others known first, and can't be begun before. An{' '}
        <b>unlocking topic</b> lets a realm build or make something new, researched once. An{' '}
        <b>improvement topic</b> has levels without end: each costs {pct(LEVEL_COST_GROWTH - 1)}{' '}
        more work and goods than the one before and gives {pct(LEVEL_GAIN_SHRINK)} of what the one
        before gave, and its Academy goes on to the next level by itself. A realm never researches
        one topic in two Academies at once.
      </p>
      <p>
        <b>Cost:</b> a topic takes scholars' time and goods, used up as a smelter uses ore: one unit
        at a time from the Academy's pile and its scholars' hands, as the work goes on. When a good
        runs out the research stands still, the card names what is missing, and one of the scholars
        fetches a load from the realm's storage. Progress is the realm's and is kept: an Academy can
        switch to another topic and come back. Goods used stay used.
      </p>
      <p>
        <b>Books:</b> scholars who finish a topic write a <b>Book</b> of it, of an improvement topic
        about the level they finished. It is left on the Academy's pile, and one of them carries it
        to the realm's nearest storage as other output is. A Book is a good like any other, weighing{' '}
        {num(BOOK_WEIGHT)} kg: it lies in piles and storages, is loaded, dropped where its carrier
        dies, looted and stolen, and every card names it by its topic and level, as{' '}
        <i>Book of Mining</i>. Losing a Book never takes away what the realm knows. A script sees a
        stock's Books under <code>books</code>, and names one in orders as{' '}
        <code>"book:mining:1"</code>.
      </p>
      <p>
        <b>Pace:</b> Intellect and the skill <b>Scholarship</b> set it: twice the Intellect, twice
        as fast, and Scholarship adds up to {pct(SCHOLARSHIP_LIMIT)} more at its most, at{' '}
        {num(SKILL_MAX.scholarship)} points. Researching teaches Scholarship as working teaches a
        work skill, and a training ground teaches it too. More scholars finish sooner: the card says
        about how long the topic takes at their pace.
      </p>
      <Table>
        <thead>
          <tr>
            <th>Topic</th>
            <th>Needs</th>
            <th>Gives</th>
            <th>Costs</th>
          </tr>
        </thead>
        <tbody>
          {TOPIC_NAMES.map((t) => {
            const spec = TOPICS[t]
            return (
              <tr key={t}>
                <td>{spec.label}</td>
                <td>{spec.needs.length ? spec.needs.map(topicLabel).join(', ') : '—'}</td>
                <td>
                  {spec.gives}
                  {isImprovement(t) && `: ${pct(spec.gain)} more at the first level`}
                </td>
                <td>
                  {goods(spec.goods)} and {duration(spec.work)} of one average scholar's work
                  {isImprovement(t) && ', the first level'}
                </td>
              </tr>
            )
          })}
        </tbody>
      </Table>
      <p>
        Nothing is locked yet: every realm still builds and makes everything while the topics are
        being added.
      </p>
    </>
  )
}
