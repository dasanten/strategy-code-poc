import fs from 'node:fs'
import { createElement } from 'react'
import { renderToStaticMarkup } from 'react-dom/server'
import ts from 'typescript'
import { describe, expect, it } from 'vitest'
import * as balance from '@csp/balance'
import {
  BATCHES_PER_DAY,
  BUILD_MATERIALS,
  BUILD_WORK,
  RAM_CREW,
  CATAPULT_REACH,
  SHOT_REACH,
  WALL_SHOT_REACH_BONUS,
  WALK_TICKS_PER_TILE,
  DELIVERY_LOAD,
  FOOD_PER_DAY,
  RECIPES,
  SCRIPT_LIBRARY_MAX_SCRIPTS,
  SCRIPT_MAX_VERSIONS,
  TICKS_PER_GAME_DAY,
  WAREHOUSE_BASE_PRICE,
  WORK_OUTPUT_PER_DAY,
  GAME_DAYS_PER_YEAR,
  TRAINING_GROUND_MAX_TRAINEES,
  TRAIN_COMBAT_FACTOR,
  TRAIN_SKILL_FACTOR,
  buildWork,
  carryCapacity,
  hungerFactor,
  teardownReturns,
  workOutput,
} from '@csp/balance'
import {
  AVERAGE,
  buildCosts,
  breakTicks,
  stoneWallCosts,
  carriageCost,
  boatCost,
  shipCost,
  ramCost,
  ramPushTicks,
  ramBreakTicks,
  catapultBreak,
  coinsPerMintWorkerDay,
  daysToWorkSkillMax,
  trainingDays,
  duration,
  goldMinersPerMintWorker,
  jobDays,
  minersPerSmelterWorker,
  residentsPerFarmer,
  transport,
  wikiResident,
  num,
  HOW_TO_TRADE_PATH,
  WIKI_PATH,
} from './wiki-view.js'
import { WIKI_TOPICS, Wiki } from './Wiki.js'

const render = () => renderToStaticMarkup(createElement(Wiki))

describe('wiki figures', () => {
  it('works them out for an average resident: no skills, every stat average', () => {
    expect(AVERAGE.skills).toEqual({})
    expect(hungerFactor(AVERAGE, 0)).toBe(1)
    expect(buildWork(AVERAGE, 0)).toBe(1)
    expect(workOutput(AVERAGE, 'food', 'farming', 0) * TICKS_PER_GAME_DAY).toBeCloseTo(
      WORK_OUTPUT_PER_DAY.food!,
    )
  })

  it('counts residents per farmer, miners per smelter worker and gold miners per mint worker', () => {
    expect(residentsPerFarmer()).toBeCloseTo(WORK_OUTPUT_PER_DAY.food! / FOOD_PER_DAY)
    expect(minersPerSmelterWorker()).toBeCloseTo(
      (BATCHES_PER_DAY.smelter! * RECIPES.smelter![0]!.input.ironOre!) /
        WORK_OUTPUT_PER_DAY.ironOre!,
    )
    expect(goldMinersPerMintWorker()).toBeCloseTo(
      (BATCHES_PER_DAY.mint! * RECIPES.mint![0]!.input.goldOre!) / WORK_OUTPUT_PER_DAY.goldOre!,
    )
    expect(coinsPerMintWorkerDay()).toBeCloseTo(
      BATCHES_PER_DAY.mint! * RECIPES.mint![0]!.output.coins!,
    )
  })

  it('prices a worker-day at the base price, and the value a smelter adds', () => {
    const [farmer] = jobDays()
    expect(farmer!.sell).toBeCloseTo(WORK_OUTPUT_PER_DAY.food! * WAREHOUSE_BASE_PRICE.food)
    expect(farmer!.buy).toBeLessThan(farmer!.sell)
    const smelter = jobDays().find((j) => j.job === 'Smelter worker')!
    const iron = BATCHES_PER_DAY.smelter! * RECIPES.smelter![0]!.output.iron!
    const ore = BATCHES_PER_DAY.smelter! * RECIPES.smelter![0]!.input.ironOre!
    expect(smelter.added).toBeCloseTo(
      iron * WAREHOUSE_BASE_PRICE.iron - ore * WAREHOUSE_BASE_PRICE.ironOre,
    )
  })

  it('times building for one average builder and returns what tearing down leaves', () => {
    for (const b of buildCosts()) {
      expect(b.buildTicks).toBeCloseTo(BUILD_WORK[b.kind]! / buildWork(AVERAGE, 0))
      expect(b.teardownTicks).toBeLessThan(b.buildTicks)
      expect(b.returned).toEqual(teardownReturns(b.kind))
    }
  })

  it('gives stone walls and gates their own rows: Stone, more work, longer to break', () => {
    const stone = stoneWallCosts()
    expect(stone.map((b) => b.name)).toEqual(['Stone wall', 'Stone gate'])
    for (const b of stone) {
      const wood = buildCosts().find((w) => w.kind === b.kind)!
      expect(b.materials).toEqual(balance.STONE_BUILD_MATERIALS[b.kind])
      expect(b.buildTicks).toBeGreaterThan(wood.buildTicks)
      expect(breakTicks(b.kind, true)).toBeGreaterThan(breakTicks(b.kind))
    }
    expect(render()).toContain('Stone wall')
  })

  it('lists a carriage apart from the buildings, timed like them', () => {
    expect(buildCosts().map((b) => b.kind)).not.toContain('carriage')
    expect(carriageCost()).toEqual({
      materials: BUILD_MATERIALS.carriage,
      buildTicks: BUILD_WORK.carriage! / buildWork(AVERAGE, 0),
    })
  })

  it('lists a boat apart from the buildings, timed like them', () => {
    expect(buildCosts().map((b) => b.kind)).not.toContain('boat')
    expect(boatCost()).toEqual({
      materials: BUILD_MATERIALS.boat,
      buildTicks: BUILD_WORK.boat! / buildWork(AVERAGE, 0),
    })
  })

  it('lists a ship apart from the buildings, far more work than a boat', () => {
    expect(buildCosts().map((b) => b.kind)).not.toContain('ship')
    expect(shipCost()).toEqual({
      materials: BUILD_MATERIALS.ship,
      buildTicks: BUILD_WORK.ship! / buildWork(AVERAGE, 0),
    })
    expect(shipCost().buildTicks).toBeGreaterThan(boatCost().buildTicks)
    expect(shipCost().materials.iron).toBeGreaterThan(0)
  })

  it('lists a ram apart from the buildings, with what it leaves broken or torn down', () => {
    expect(buildCosts().map((b) => b.kind)).not.toContain('ram')
    const ram = ramCost()
    expect(ram.materials).toEqual(BUILD_MATERIALS.ram)
    expect(ram.materials.iron).toBeGreaterThan(0)
    expect(ram.buildTicks).toBe(BUILD_WORK.ram! / buildWork(AVERAGE, 0))
    expect(ram.teardownTicks).toBeLessThan(ram.buildTicks)
    // Broken it leaves less than torn down, as with walls.
    expect(ram.broken.wood!).toBeLessThan(ram.tornDown.wood!)
    expect(RAM_CREW).toBeGreaterThan(1)
  })

  it('has a ram break a wall far sooner than one resident’s blows, stone slower', () => {
    expect(ramBreakTicks('wall') * 4).toBeLessThan(breakTicks('wall'))
    expect(ramBreakTicks('gate', true)).toBeGreaterThan(ramBreakTicks('gate'))
  })

  it('builds a catapult of Wood, Iron and Stone that outshoots a wall archer, a Stone a shot', () => {
    expect(buildCosts().map((b) => b.kind)).not.toContain('catapult')
    const catapult = ramCost('catapult')
    expect(catapult.materials).toEqual(BUILD_MATERIALS.catapult)
    expect(catapult.materials.stone).toBeGreaterThan(0)
    expect(CATAPULT_REACH).toBeGreaterThan((SHOT_REACH.bow ?? 0) + WALL_SHOT_REACH_BONUS)
    const stone = catapultBreak('gate', true)
    expect(stone.shots).toBeGreaterThan(catapultBreak('wall').shots)
    expect(stone.ticks).toBeGreaterThan(ramBreakTicks('gate', true))
  })

  it('pushes a ram slower than walking, slowest in forest', () => {
    const [plains, forest, road] = ramPushTicks()
    expect(plains!.ticks).toBeGreaterThan(WALK_TICKS_PER_TILE)
    expect(forest!.ticks).toBeGreaterThan(plains!.ticks)
    expect(road!.ticks).toBeLessThan(plains!.ticks)
  })

  it('moves more goods by carriage on plains than on foot, and none into mountains', () => {
    const plains = transport().find((t) => t.terrain === 'Plains')!
    expect(plains.footKgTiles).toBeCloseTo(plains.footTiles * carryCapacity(AVERAGE, 0))
    expect(plains.carriageKgTiles).toBeGreaterThan(plains.footKgTiles)
    expect(transport().find((t) => t.terrain === 'Mountain')!.carriageTiles).toBe(0)
  })

  it('takes stronger, skilled workers into account', () => {
    const strong = wikiResident({ strength: 15 }, { mining: 10 })
    expect(workOutput(strong, 'ironOre', 'mining', 0) * TICKS_PER_GAME_DAY).toBeCloseTo(
      WORK_OUTPUT_PER_DAY.ironOre! * 1.5 * 1.1,
    )
  })

  it('says game time first and real time after', () => {
    expect(duration(4 * TICKS_PER_GAME_DAY)).toBe('4 game days (24 min)')
    expect(duration(TICKS_PER_GAME_DAY)).toBe('1 game day (6 min)')
    expect(duration(TICKS_PER_GAME_DAY / 8)).toBe('3 game hours (45 s)')
    expect(duration(2)).toBe('8 game minutes (2 s)')
  })
})

describe('wiki page', () => {
  const folder = new URL('./', import.meta.url)
  const files = fs
    .readdirSync(folder)
    .filter((name) => !name.includes('.test.'))
    .map((name) => new URL(name, folder))
  /** The page shell, every topic and the pieces they share. */
  const pageFiles = files.filter((f) => f.pathname.endsWith('.tsx'))
  const helperFiles = files.filter((f) => f.pathname.endsWith('.ts'))

  it('explains Zeal and rallying the crew with the balance numbers', () => {
    const html = render()
    expect(html).toContain('id="zeal"')
    expect(html).toContain(`at ${balance.RALLY_PACE} times their pace`)
    expect(html).toContain(`holds ${balance.ZEAL_CAP_HOURS} game hours of rallying`)
    const hours = (balance.ZEAL_FILL_TICKS * balance.TICK_MS) / 3_600_000
    expect(html).toContain(`about ${hours} real hours`)
    expect(html).toContain('No script can rally the crew')
    expect(html).toContain('takes the rally up again')
  })

  it('has a section with an anchor for every topic', () => {
    const html = render()
    for (const t of WIKI_TOPICS) expect(html).toContain(`id="${t.id}"`)
    expect(html).toContain('href="#food"')
  })

  it('types no number itself: every figure comes from the balance', () => {
    // Fine to type: quoted examples of what the game shows, a param's values for off and on, and
    // the 45° either side of a compass direction (geometry, not balance).
    const allowed = [/“[^”]*”/g, /"[^"]*"/g, /\b0\b/g, /\bset to 1\b/g, /\b45°/g]
    const typed: string[] = []
    let read = 0
    for (const file of pageFiles) {
      const source = fs.readFileSync(file, 'utf8')
      const tree = ts.createSourceFile(
        file.pathname,
        source,
        ts.ScriptTarget.Latest,
        true,
        ts.ScriptKind.TSX,
      )
      // The text between the tags, with a gap where a tag or an expression stood.
      let text = ''
      const visit = (node: ts.Node): void => {
        if (ts.isJsxText(node)) text += node.text
        else {
          const child =
            ts.isJsxExpression(node) && !ts.isJsxAttribute(node.parent)
              ? node.expression
              : undefined
          if (child && (ts.isNumericLiteral(child) || ts.isStringLiteral(child))) text += child.text
          ts.forEachChild(node, visit)
        }
        text += ' '
      }
      visit(tree)
      read += text.trim().length
      for (const pattern of allowed) text = text.replace(pattern, ' ')
      typed.push(
        ...(text.match(/[^\n]*\d[^\n]*/g) ?? []).map((l) => `${file.pathname}: ${l.trim()}`),
      )
    }
    // The text really was read: a test that finds nothing to check must not pass.
    expect(read).toBeGreaterThan(render().length / 10)
    expect(typed).toEqual([])
  })

  it('drops no space after a tag or an expression that ends a line (#1872)', () => {
    // JSX drops the line break between `{realTimeOf(…)}` or `</code>` and the text on the next
    // line, so "15 s" and "of real time" read "15 sof real time". Such a line ends in `{' '}`.
    const glued: string[] = []
    for (const file of pageFiles) {
      const source = fs.readFileSync(file, 'utf8')
      const tree = ts.createSourceFile(
        file.pathname,
        source,
        ts.ScriptTarget.Latest,
        true,
        ts.ScriptKind.TSX,
      )
      const visit = (node: ts.Node): void => {
        if (ts.isJsxElement(node) || ts.isJsxFragment(node)) {
          const kids = node.children
          kids.forEach((kid, i) => {
            const before = kids[i - 1]
            if (!ts.isJsxText(kid) || !before || ts.isJsxText(before)) return
            const space =
              ts.isJsxExpression(before) &&
              before.expression !== undefined &&
              ts.isStringLiteral(before.expression) &&
              /\s$/.test(before.expression.text)
            if (space) return
            if (/^[ \t]*\r?\n\s*[\p{L}\p{N}(“"]/u.test(kid.text))
              glued.push(`${file.pathname}: ${before.getText().slice(-40)}⏎${kid.text.trim().slice(0, 30)}`)
          })
        }
        ts.forEachChild(node, visit)
      }
      visit(tree)
    }
    expect(glued).toEqual([])
  })

  it('imports no number from @csp/shared: they come from the JSON Rust writes (@csp/balance)', () => {
    for (const file of [...pageFiles, ...helperFiles]) {
      const source = fs.readFileSync(file, 'utf8')
      const shared = [...source.matchAll(/import\s*\{([^}]*)\}\s*from\s*'@csp\/shared'/g)]
        .flatMap((m) => m[1]!.split(','))
        .map((name) => name.trim())
        .filter((name) => name && !name.startsWith('type '))
      // What stays on @csp/shared is lists and names (rules' words, not numbers): T88.2 and T88.3.
      expect(shared.filter((name) => name in balance)).toEqual([])
    }
  })

  it('changes when a balance number changes', () => {
    const food = WORK_OUTPUT_PER_DAY.food!
    const house = BUILD_MATERIALS.house
    try {
      WORK_OUTPUT_PER_DAY.food = 9
      BUILD_MATERIALS.house = { wood: 77 }
      const html = render()
      expect(html).toContain(`One average farmer feeds ${9 / FOOD_PER_DAY} residents`)
      expect(html).toContain('77 wood')
    } finally {
      WORK_OUTPUT_PER_DAY.food = food
      BUILD_MATERIALS.house = house
    }
    expect(render()).toContain(`One average farmer feeds ${food / FOOD_PER_DAY} residents`)
  })
})

describe('the Wiki’s Scripting budgets topic', () => {
  it('lists the library caps from the balance (`CONTEXT.md`: Library cap)', () => {
    const html = render()
    expect(html).toContain(`holds at most ${SCRIPT_LIBRARY_MAX_SCRIPTS} scripts`)
    expect(html).toContain(`keeps at most ${SCRIPT_MAX_VERSIONS} versions`)
  })
})

describe('training pace', () => {
  it('takes an average learner a stat’s bonus to its cap in half a game year, a work skill and Combat by their factors', () => {
    expect(trainingDays('strength')).toBeCloseTo(GAME_DAYS_PER_YEAR / 2)
    expect(trainingDays('mining')).toBeCloseTo(daysToWorkSkillMax / TRAIN_SKILL_FACTOR)
    expect(trainingDays('combat')).toBeCloseTo(GAME_DAYS_PER_YEAR / TRAIN_COMBAT_FACTOR)
  })

  it('the Wiki’s Training section says the same', () => {
    const html = render()
    const section = html.slice(html.indexOf('id="training"'), html.indexOf('id="food"'))
    expect(section).toContain(`${TRAIN_SKILL_FACTOR} times as fast as by working`)
    expect(section).toContain(`Up to ${TRAINING_GROUND_MAX_TRAINEES} train at a ground`)
  })
})

describe('the Wiki’s How to trade topic (`CONTEXT.md`: Trade section)', () => {
  it('is a section the trade section’s link lands on', () => {
    const [path, anchor] = HOW_TO_TRADE_PATH.split('#')
    expect(path).toBe(WIKI_PATH)
    expect(WIKI_TOPICS.map((t) => t.id)).toContain(anchor)
    const html = render()
    expect(html).toContain(`id="${anchor}"`)
    expect(html).toContain('How to trade')
  })

  it('covers where trade happens, sending a trader, NPC cities, delivery and transfer', () => {
    const html = render()
    const section = html.slice(html.indexOf('id="how-to-trade"'), html.indexOf('id="trade"'))
    for (const heading of [
      'Sending a trader',
      'Buying and selling',
      'Swapping',
      'What an NPC city buys and sells',
      'Delivery',
      'Transfer',
    ]) {
      expect(section).toContain(`<h3>${heading}</h3>`)
    }
    expect(section).toContain('Trade here')
    expect(section).toContain(`at most ${DELIVERY_LOAD} kg`)
  })
})

describe('the Wiki’s Gathering section (`CONTEXT.md`: Gathering, Patch)', () => {
  it('renders its numbers from the balance', () => {
    const html = render()
    const at = html.indexOf('id="gathering"')
    expect(at).toBeGreaterThan(-1)
    const section = html.slice(at, html.indexOf('</section>', at))
    const pace = balance.GATHER_PER_DAY as Record<string, number>
    for (const n of [
      pace.wood!,
      pace.food!,
      pace.stone!,
      balance.PATCH_SIZE,
      balance.GATHER_REACH,
    ]) {
      expect(section).toContain(num(n))
    }
    expect(section).toContain('picked over')
    expect(section).toContain('<code>gather(good)</code>')
    // The first steps of a new city point to it.
    expect(html).toContain('href="#gathering"')
  })
})

describe('the Wiki’s Drifters part (`CONTEXT.md`: Drifter)', () => {
  it('gives the cap, the distance and the Food from the balance', () => {
    const html = render()
    expect(html).toContain('<b>Drifters.</b>')
    expect(html).toContain(`fewer than ${balance.DRIFTER_REALM_CAP} residents`)
    expect(html).toContain(
      `${balance.DRIFTER_DISTANCE_MIN} to ${balance.DRIFTER_DISTANCE_MAX} tiles from the town hall`,
    )
    expect(html).toContain(`${balance.DRIFTER_FOOD} Food for`)
  })
})
