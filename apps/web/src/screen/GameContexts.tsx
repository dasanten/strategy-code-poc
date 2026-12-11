import type { ReactNode } from 'react'
import type { useCityView } from '../city/useCityView.js'
import { InTheirDay, useInTheirDay } from '../residents/in-their-day.js'
import { CustomiseContext, type Customising } from '../script/Customise.js'
import type { ClientWorld } from '../world/useWorld.js'

/** What parts deep in the screen's cards and lists ask of the game, so it needn't be handed down. */
export function GameContexts({
  customise,
  world,
  selectedIds,
  cityView,
  children,
}: {
  customise: Customising
  world: ClientWorld | null
  selectedIds: readonly string[]
  cityView: Pick<ReturnType<typeof useCityView>, 'cityId'>
  children: ReactNode
}) {
  return (
    <CustomiseContext.Provider value={customise}>
      <InTheirDay.Provider value={useInTheirDay(world, selectedIds, cityView.cityId)}>
        {children}
      </InTheirDay.Provider>
    </CustomiseContext.Provider>
  )
}
