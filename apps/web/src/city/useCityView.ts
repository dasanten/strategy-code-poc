import { useEffect, useState } from 'react'
import { ENTER_SCALE } from '../map/city-hold.js'
import { isNewRealm } from '../map/legend.js'
import type { useMapFocus } from '../map/useMapFocus.js'
import { knownOf } from '../residents/relocate-view.js'
import type { ClientWorld, useWorld } from '../world/useWorld.js'
import { cityPlace } from './cities-tab-view.js'
import { cityToShow, enterProblem, rememberView, shownZoom, viewAtStart } from './entering.js'

/**
 * Which view the map is in (`CONTEXT.md`: City view, Overview): the city whose view the Player
 * entered, or none for the overview. Entering a city watches it (`CONTEXT.md`: Watching), and the
 * server ends the view when it ends the watching.
 */
export function useCityView(
  world: ClientWorld | null,
  { watchCity, watchEnded }: Pick<ReturnType<typeof useWorld>, 'watchCity' | 'watchEnded'>,
  show: ReturnType<typeof useMapFocus>['show'],
) {
  const [cityId, setCityId] = useState<string>()
  // Why the view ended by itself, until the Player puts the notice away or enters another.
  const [ended, setEnded] = useState<string>()
  const realmId = world?.home.realmId

  const changeTo = (id: string | undefined) => {
    setCityId(id)
    if (id !== undefined) setEnded(undefined)
    if (realmId) rememberView(realmId, id)
    watchCity(id)
  }
  const enter = (id: string) => {
    if (!world || enterProblem(world, id) !== undefined) return
    changeTo(id)
    const hall = cityPlace(
      id,
      knownOf(world.cities, world.lastSeen.cities),
      knownOf(world.buildings, world.lastSeen.buildings),
    )
    if (hall) show({ ...hall, zoom: (scale) => Math.max(scale, ENTER_SCALE) })
  }
  const leave = () => {
    if (cityId !== undefined) changeTo(undefined)
  }

  // The view the tab comes back to, or a new realm's starting city, once its world has come.
  useEffect(() => {
    if (!world) return
    const start = viewAtStart(world, isNewRealm(world.events, world.tick))
    if (start !== undefined) enter(start)
    else leave()
    // Once per realm: after that the Player says which view it is.
  }, [realmId])

  useEffect(() => {
    if (!watchEnded || cityId !== watchEnded.cityId || !world) return
    const city = knownOf(world.cities, world.lastSeen.cities).find((c) => c.id === cityId)
    changeTo(undefined)
    setEnded(`You are out of ${city?.name ?? 'the city'}’s view: ${watchEnded.reason}.`)
    // Once for each time the server ends it.
  }, [watchEnded])

  return {
    cityId,
    ended,
    putEndedAway: () => setEnded(undefined),
    enter,
    leave,
    /**
     * Shows a place on the map: in the view of the city in whose reach it lies, else on the
     * overview. `home` is the home city of who or what stands there; `someone` says it is
     * someone picked, who is then drawn (`shownZoom`).
     */
    showOnMap: (x: number, y: number, home?: string | null, someone = false) => {
      const city = world && cityToShow(world, { x, y, cityId: home })
      if (!city) leave()
      else if (city !== cityId) changeTo(city)
      const zoom = shownZoom(city !== undefined && city !== cityId, someone)
      show({ x, y, ...(zoom ? { zoom } : {}) })
    },
  }
}
