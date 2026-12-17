import { firstDayPlaces, firstDayShown } from '../realm/first-day.js'
import { FirstDayCard } from '../realm/FirstDayCard.js'
import { FirstHourCard, PromptNotice, type FirstHourActions } from '../realm/FirstHourCard.js'
import { firstHourShown } from '../realm/first-hour.js'
import type { FirstHourState } from '../realm/useFirstHour.js'
import { useCityAlarms } from '../city/useCityAlarms.js'
import type { Account } from '@csp/shared-types'
import { CreativeBar } from '../creative/CreativeBar.js'
import { showsCreativeBar } from '../creative/creative-bar.js'
import { HORSE_GRANT_HORSES } from '@csp/balance'
import { openDiplomacy } from './hud-view.js'
import {
  GroupReportNotice,
  HorseOfferNotice,
  TraderVisitNotice,
  IncomingNotice,
  NoticeLane,
} from './Hud.js'
import { laneNotices, visitKey } from './notices-view.js'
import {
  insideCityLine,
  pickHint,
  picksWallLine,
  pickPrompt,
  useTouchScreen,
} from '../pick/pick-mode.js'
import { enterProblem } from '../city/entering.js'
import { CityAlarmNotice, CityViewBar, CityViewEnded } from '../city/CityView.js'
import { knownOf } from '../residents/relocate-view.js'
import { PickBanner } from '../pick/PickBanner.js'

import type { ClientWorld } from '../world/useWorld.js'
import { type GroupOrders } from '../residents/useGroupOrders.js'
import { useFirstDay, type Notices } from './useNotices.js'
import {
  type CityView,
  type Live,
  type Picker,
  type OpenCity,
  type SidebarTabs,
} from './game-wiring.js'

interface GameNoticesProps {
  world: ClientWorld | null
  account: Account
  phone: boolean
  picker: Picker
  /** What the pick waiting for a tile would do under the pointer (`usePick`). */
  preview: ReturnType<Picker['preview']>
  tabs: SidebarTabs
  notices: Notices
  firstDay: ReturnType<typeof useFirstDay>
  firstHour: FirstHourState
  /** Picks residents: one shows their card (`Game`). */
  select: (ids: string[]) => void
  selectedIds: readonly string[]
  groupOrders: Pick<GroupOrders, 'groupReport' | 'setGroupReport'>
  city: OpenCity
  cityView: CityView
  sendOrder: Live['sendOrder']
}

/** Every notice in one lane under the top bar (`CONTEXT.md`: Notices). */
export function GameNotices(props: GameNoticesProps) {
  const { world, account, phone, picker, preview, sendOrder, cityView } = props
  const { openTab, setOpenTab, setSidebar } = props.tabs
  const { demandNotice, putDemandsAway, incomingNotice, incomingAt, putIncomingAway } =
    props.notices
  const { dismissedVisits, setDismissedVisits } = props.notices
  const { reportFirstDay, dismissFirstDay } = props.firstDay
  const firstHour = props.firstHour
  const { groupReport, setGroupReport } = props.groupOrders
  const { setOpenCityId, setTradeAt } = props.city
  const alarms = useCityAlarms(world, cityView.cityId)
  // What the map waits for while an order that needs a target is given (ADR 0012: pick mode).
  const touch = useTouchScreen()
  const pick = picker.target
  const cancelPick = picker.cancel
  // The city whose view the pick waits for, its emblem picked on the overview.
  const asked =
    world && picker.cityAsked
      ? knownOf(world.cities, world.lastSeen.cities).find((c) => c.id === picker.cityAsked)
      : undefined
  const insideOf = (city: { id: string; name: string }) => {
    const problem = world ? enterProblem(world, city.id) : undefined
    const onEnter = () => {
      picker.forgetCity()
      cityView.enter(city.id)
    }
    return {
      line: insideCityLine(city.name, problem),
      city: city.name,
      ...(problem ? {} : { onEnter }),
    }
  }
  const viewed =
    world &&
    cityView.cityId &&
    knownOf(world.cities, world.lastSeen.cities).find((c) => c.id === cityView.cityId)
  // The farm of the city drifters come to (`CONTEXT.md`: Food prompt), to show.
  const foodCityId = world && (world.drifters?.cityId ?? world.home.cityId)
  const farm = world?.buildings.find((b) => b.kind === 'farm' && b.cityId === foodCityId)
  const showFarm = farm && { label: 'Show the farm', run: () => cityView.showOnMap(farm.x, farm.y) }
  // Where each first-hour step is done, where a button can take the Player there.
  const firstHourActions: FirstHourActions = {
    pair: { label: 'Residents', run: () => setOpenTab('residents') },
    ...(showFarm ? { foodSurplus: showFarm } : {}),
    script: { label: 'Scripts', run: () => setOpenTab('scripts') },
    trade: { label: 'Cities', run: () => setOpenTab('cities') },
    academy: { label: 'Research', run: () => setOpenTab('research') },
    research: { label: 'Research', run: () => setOpenTab('research') },
  }
  const toResearch = { label: 'Research', run: () => setOpenTab('research') }
  const pair = firstHour.pairPrompt
  return (
    <NoticeLane phone={phone}>
      {/* First in the lane under the top bar, so the notices stack below it. */}
      {showsCreativeBar(account) && <CreativeBar tick={world?.tick} />}
      {viewed && <CityViewBar city={viewed.name} onLeave={cityView.leave} />}
      {laneNotices({
        pick: pick !== undefined,
        horseOffer: world?.horseOffer,
        demand: demandNotice !== undefined,
        incoming: incomingNotice !== undefined,
        firstDay: world !== null && firstDayShown(world.firstDay),
        firstHour: world !== null && firstHourShown(world.firstHour, world.firstDay),
        pairPrompt: firstHour.pairPrompt !== undefined,
        foodPrompt: firstHour.foodPrompt !== undefined,
        scholarsPrompt: firstHour.scholarsPrompt !== undefined,
        topicPrompt: firstHour.topicPrompt !== undefined,
        cityAlarm: alarms.shown.length > 0,
        traderVisit: world?.traderVisits.some((v) => !dismissedVisits.has(visitKey(v))),
        groupReport: groupReport !== undefined,
        cityViewEnded: cityView.ended !== undefined,
      }).map((kind) =>
        kind === 'pick' && pick ? (
          <PickBanner
            key={kind}
            prompt={pickPrompt(pick, touch)}
            hint={pickHint(pick)}
            material={
              picksWallLine(pick)
                ? { value: picker.wallMaterial, onChange: picker.setWallMaterial }
                : undefined
            }
            under={pick.kind === 'plan' && pick.error ? undefined : preview?.label}
            onConfirm={
              picker.pickAt?.tapped
                ? () => picker.pickTile(picker.pickAt!.x, picker.pickAt!.y)
                : undefined
            }
            onWaypoints={
              world && world.waypoints.length > 0 && openTab !== 'waypoints'
                ? () => setOpenTab('waypoints')
                : undefined
            }
            onCancel={cancelPick}
            inside={asked && insideOf(asked)}
          />
        ) : kind === 'horseOffer' ? (
          <HorseOfferNotice
            key={kind}
            horses={HORSE_GRANT_HORSES}
            onClaim={() => sendOrder({ kind: 'claimHorses' })}
          />
        ) : kind === 'demand' && demandNotice ? (
          <IncomingNotice
            key={kind}
            line={demandNotice}
            onOpen={() => setSidebar((s) => openDiplomacy(s, 'demands'))}
            onDismiss={putDemandsAway}
          />
        ) : kind === 'incoming' && incomingNotice ? (
          <IncomingNotice
            key={kind}
            line={incomingNotice}
            onShow={incomingAt && (() => cityView.showOnMap(incomingAt.x, incomingAt.y))}
            onOpen={() => setSidebar((s) => openDiplomacy(s, 'directOffers'))}
            onDismiss={putIncomingAway}
          />
        ) : kind === 'firstDay' && world ? (
          <FirstDayCard
            key={kind}
            card={world.firstDay}
            places={firstDayPlaces(world, props.selectedIds)}
            onShow={(at) => cityView.showOnMap(at.x, at.y, at.cityId)}
            onWiki={() => reportFirstDay('openWiki')}
            onDismiss={dismissFirstDay}
          />
        ) : kind === 'firstHour' && world ? (
          <FirstHourCard
            key={kind}
            card={world.firstHour}
            actions={firstHourActions}
            onHide={() => firstHour.hideFirstHour(true)}
          />
        ) : kind === 'pairPrompt' && pair ? (
          <PromptNotice
            key={kind}
            kind="pair"
            line={`Nobody is paired: pair ${pair[0].name} and ${pair[1].name}, and in time a child comes.`}
            action={{
              label: 'Pair them',
              run: () => {
                void sendOrder({ kind: 'pair', residentId: pair[0].id, partnerId: pair[1].id })
                firstHour.dismissPrompt('pair')
              },
            }}
            onDismiss={() => firstHour.dismissPrompt('pair')}
          />
        ) : kind === 'foodPrompt' && firstHour.foodPrompt ? (
          <PromptNotice
            key={kind}
            kind="food"
            line={firstHour.foodPrompt}
            action={showFarm}
            onDismiss={() => firstHour.dismissPrompt('food')}
          />
        ) : kind === 'scholarsPrompt' && firstHour.scholarsPrompt ? (
          <PromptNotice
            key={kind}
            kind="scholars"
            line={firstHour.scholarsPrompt}
            action={toResearch}
            onDismiss={() => firstHour.dismissPrompt('scholars')}
          />
        ) : kind === 'topicPrompt' && firstHour.topicPrompt ? (
          <PromptNotice
            key={kind}
            kind="topic"
            line={firstHour.topicPrompt}
            action={toResearch}
            onDismiss={() => firstHour.dismissPrompt('topic')}
          />
        ) : kind === 'cityAlarm' ? (
          alarms.shown.map((a) => (
            <CityAlarmNotice
              key={a.key}
              line={a.line}
              onEnter={() => cityView.enter(a.cityId)}
              onDismiss={() => alarms.dismiss(a.key)}
            />
          ))
        ) : kind === 'traderVisit' && world ? (
          world.traderVisits
            .filter((v) => !dismissedVisits.has(visitKey(v)))
            .map((v) => (
              <TraderVisitNotice
                key={visitKey(v)}
                visit={v}
                tick={world.tick}
                onShow={() => cityView.showOnMap(v.x, v.y)}
                onTrade={() => {
                  setOpenCityId(v.cityId)
                  setTradeAt({ buildingId: v.traderId })
                  setOpenTab('cities')
                }}
                onDismiss={() => setDismissedVisits((seen) => new Set([...seen, visitKey(v)]))}
              />
            ))
        ) : kind === 'groupReport' && groupReport ? (
          <GroupReportNotice
            key={kind}
            report={groupReport}
            onDismiss={() => setGroupReport(undefined)}
          />
        ) : kind === 'cityViewEnded' && cityView.ended ? (
          <CityViewEnded key={kind} line={cityView.ended} onDismiss={cityView.putEndedAway} />
        ) : null,
      )}
    </NoticeLane>
  )
}
