import { type ControlMode } from '../realm/control-mode.js'
import type { Account } from '@csp/shared-types'
import { api } from '../world/api.js'
import { clearTerrainCache } from '../map/terrain-cache.js'
import { toggleTab } from './hud-view.js'
import { logOut } from './logout.js'
import { PhoneMenu, RealmBar, TopBar } from './Hud.js'

import type { ClientWorld } from '../world/useWorld.js'
import { useFirstDay, type Notices } from './useNotices.js'
import { useTopBarGoods } from './useTopBarGoods.js'
import { firstHourCount, firstHourOpen } from '../realm/first-hour.js'
import type { FirstHourState } from '../realm/useFirstHour.js'
import { leadership, type Live, type RealmOrderState, type SidebarTabs } from './game-wiring.js'

interface GameHudProps {
  world: ClientWorld | null
  account: Account
  status: Live['status']
  phone: boolean
  /** The goods in the top bar (`useTopBarGoods`). */
  goods: ReturnType<typeof useTopBarGoods>
  tabs: SidebarTabs
  /** The marks on the sidebar's strip (`useNotices`). */
  marks: Notices['marks']
  controlMode: ControlMode
  /** Switches the control mode, dropping what only unit control mode commands (`Game`). */
  switchControlMode: (mode: ControlMode) => void
  realm: RealmOrderState
  reportFirstDay: ReturnType<typeof useFirstDay>['reportFirstDay']
  /** The first-hour card, to open again while hidden (`CONTEXT.md`: First hour). */
  firstHour: FirstHourState
  onLoggedOut: () => void
}

/** The top bar, the realm bar in realm control mode, and on a phone the menu the HUD folds into. */
export function GameHud(props: GameHudProps) {
  const { world, account, status, phone, goods, marks, controlMode, switchControlMode } = props
  const { realm, reportFirstDay, firstHour, onLoggedOut } = props
  // The first-hour card hidden for now, with steps left: the top bar opens it again.
  const reopen =
    world && world.firstHour.hidden && firstHourOpen(world.firstHour, world.firstDay)
      ? { count: firstHourCount(world.firstHour), onOpen: () => firstHour.hideFirstHour(false) }
      : undefined
  const { openTab, setOpenTab } = props.tabs
  const { realmBarOpen } = realm
  const { leader, heirShown } = leadership(world)
  const homeCity = world?.cities.find((c) => c.id === world.home.cityId)
  const pickHeir = () => setOpenTab('residents')
  const logout = () =>
    logOut({
      leave: onLoggedOut,
      endSession: api.logout,
      // The explored terrain this browser kept is the Player's alone (ADR 0034).
      clearKept: () => clearTerrainCache(),
    })
  return (
    <>
      <TopBar
        phone={phone}
        realm={world ? (world.home.realmName ?? leader?.name) : undefined}
        account={account.name}
        cityName={homeCity?.name}
        tick={world?.tick}
        status={status}
        goods={goods}
        leader={leader?.name}
        heir={heirShown}
        onPickHeir={pickHeir}
        onLogout={logout}
        onWiki={() => reportFirstDay('openWiki')}
        firstHour={reopen}
        control={world ? { mode: controlMode, onSwitch: switchControlMode } : undefined}
        zeal={world?.zeal}
        zealDraining={leader?.order?.kind === 'rally'}
      />
      {/* On a phone an open sidebar tab fills the screen, and the realm bar gives way to it as the
          command bar does (#1880). */}
      {world && controlMode === 'realm' && !(phone && openTab) && (
        <RealmBar phone={phone} open={realmBarOpen} onOpen={realm.openBar} />
      )}
      {phone && (
        <PhoneMenu
          open={openTab}
          onToggle={(id) => setOpenTab((open) => toggleTab(open, id))}
          marked={marks.strip}
          goods={goods}
          leader={leader?.name}
          heir={heirShown}
          onPickHeir={pickHeir}
          account={account.name}
          onLogout={logout}
          onWiki={() => reportFirstDay('openWiki')}
        firstHour={reopen}
          zeal={world?.zeal}
          zealDraining={leader?.order?.kind === 'rally'}
        />
      )}
    </>
  )
}
