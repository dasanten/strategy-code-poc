import {
  ACADEMY_MAX_SCHOLARS,
  BOOK_PRICE_PER_SCHOLAR_DAY,
  BOOK_WAREHOUSE_FLOOR,
  BOOK_COST_SHARE,
  BOOK_WEIGHT,
  CROP_ROTATION_FOOD_GAIN,
  FOOTPRINT,
  HQ_FLOOR_FACTOR,
  IRON_PLOUGHS_FOOD_GAIN,
  LEVEL_COST_GROWTH,
  LEVEL_GAIN_SHRINK,
  NPC_SCHOLAR_SHARE,
  SCHOLARSHIP_LIMIT,
  SKILL_MAX,
} from '@csp/balance'
import { topicGain } from '@csp/lang-wasm'
import type { Topic } from '@csp/shared-types'
import { goods } from './names.js'
import { Table } from './parts.js'
import { buildCosts, duration, num, pct } from './wiki-view.js'
import { TOPICS, TOPIC_NAMES, isImprovement, topicLabel } from '../research/research-view.js'

/** The levels the improvements table shows what they give at. */
const SHOWN_LEVELS = [1, 5]

/** What each improvement topic makes more of, in the wiki's words. */
const IMPROVES: Partial<Record<Topic, string>> = {
  forestry: 'Wood from a lumber camp, a worker',
  deepMining: 'Stone from a quarry and ore and coal from a mine, a worker',
  buildingMethods: 'work put into building, tearing down and repairing',
  fortification: 'the damage a wall, gate or tower takes before it falls',
  wagonMaking: 'the weight a carriage holds',
  teaching: 'every skill learned, by doing and by training',
}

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
        <b>Buying and selling Books:</b> a Book trades as goods do, by its title: at a Trade Org
        warehouse, at an NPC city's storage, with a wandering trader, in offers and swaps. Its price
        comes from its topic: {num(BOOK_PRICE_PER_SCHOLAR_DAY)} coins for every game day of work its
        level takes one scholar, moved by stock as any price. The Trade Organization knows every
        unlocking topic and keeps {num(BOOK_WAREHOUSE_FLOOR)} Book of each at a trading post's
        warehouse, {num(BOOK_WAREHOUSE_FLOOR * HQ_FLOOR_FACTOR)} at its HQ, which tops them up each
        game day. An NPC city sells the Books it holds, but buys none, as it keeps none in reserve.
        The trade form says of each Book whether your realm knows it.
      </p>
      <p>
        <b>Learning from a Book:</b> a Book of a topic the realm doesn't know yet, at its Academy (on
        the pile or in a scholar's hands), makes that topic cost {pct(BOOK_COST_SHARE)} of its work
        and goods. The Book stays, and lacking one there, a scholar fetches it from the realm's
        nearest storage that holds it. What the topic needs must still be known first: the
        Academy's card says why a Book there helps nothing yet. A Book of an improvement level helps
        with every level up to its own, and progress already made counts.
      </p>
      <p>
        <b>Pace:</b> Intellect and the skill <b>Scholarship</b> set it: twice the Intellect, twice
        as fast, and Scholarship adds up to {pct(SCHOLARSHIP_LIMIT)} more at its most, at{' '}
        {num(SKILL_MAX.scholarship)} points. Researching teaches Scholarship as working teaches a
        work skill, and a training ground teaches it too. More scholars finish sooner: the card says
        about how long the topic takes at their pace.
      </p>
      <p>
        <b>The Research tab</b> in the sidebar (Realm) shows the whole tree, step by step: each
        topic known, being researched (at which Academy, how far), open or not open yet. Tapping a
        topic opens its card: what it gives and needs, what its next level takes of each good and
        how much of it the realm's storages hold, and for an improvement topic its level and next
        gain. <i>Send scholars</i> picks one of the realm's Academies and goes on to the who-list,
        as Research on the Academy's card does, the highest Intellect first, as it sets a scholar's
        pace; with no Academy the tab offers to build one. It shows only the realm's own research.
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
        <b>What they give:</b> a topic counts for everything of the realm that knows it: the work
        its residents do, the walls and carriages it holds. <b>Crop rotation</b> makes each farmer
        make {pct(CROP_ROTATION_FOOD_GAIN)} more Food, and <b>Iron ploughs</b>{' '}
        {pct(IRON_PLOUGHS_FOOD_GAIN)} more again; neither has levels. The improvements give, at
        their levels:
      </p>
      <Table>
        <thead>
          <tr>
            <th>Improvement</th>
            <th>Gives</th>
            {SHOWN_LEVELS.map((l) => (
              <th key={l}>Level {l}</th>
            ))}
            <th>At most</th>
          </tr>
        </thead>
        <tbody>
          {TOPIC_NAMES.filter(isImprovement).map((t) => (
            <tr key={t}>
              <td>{topicLabel(t)}</td>
              <td>{IMPROVES[t]}</td>
              {SHOWN_LEVELS.map((l) => (
                <td key={l}>{pct(topicGain(t, l))} more</td>
              ))}
              <td>{pct(TOPICS[t].gain / (1 - LEVEL_GAIN_SHRINK))} more</td>
            </tr>
          ))}
        </tbody>
      </Table>
      <p>
        Fortification makes each blow on a wall, gate or tower do that much less. The cards show the
        numbers with what the realm knows in: Workplace amounts, how long a site takes, what a
        carriage holds, and the Academy's card what the topic gives now and what its next level
        adds.
      </p>
      <p>
        <b>NPC cities</b> research too, each a realm of its own. Once its Food is above its reserve
        it builds an Academy and puts spare hands in it as scholars, never while its Food runs short.
        While its Food is well above its reserve it keeps one scholar for every{' '}
        {num(1 / NPC_SCHOLAR_SHARE)} grown residents, as many as its Academy has room for: past its
        spare hands, its farmers beyond those that feed it come first, then those working for what
        it holds most of. They stop as soon as its Food falls below its reserve.
        It picks first the way to a good it is short of and can't make, then what suits its
        stance and temperament, then improvement levels. A daughter city knows what its mother knew
        at its founding; a city that becomes self-managed knows what its realm knew. The Trade
        Organization knows every unlocking topic and researches nothing.
      </p>
      <p>
        <b>Starting set:</b> without research a realm builds town halls, houses, storages, farms,
        lumber camps, quarries, wooden walls and gates, roads, stables, carriages and the Academy,
        and gathers by hand. Beginning anything else needs its topic (the table above says which),
        and so does making a good: the Build menu and a smithy's list show what is locked and the
        topic it needs. What stands is used, not built: a workplace the realm took over works on and
        makes what it is built for, but a second can't be begun. Goods need no knowledge to carry,
        trade or equip. In a new world NPC cities know the starting set only too; each of their
        soldiers starts with an iron Spear.
      </p>
    </>
  )
}
