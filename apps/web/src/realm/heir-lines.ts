import type { HeirLapse } from '@csp/shared-types'

/** Why the heir lapsed, in words (`CONTEXT.md`: Heir). */
export function heirLapsedText(heir: string, why: HeirLapse): string {
  switch (why) {
    case 'died':
      return `Your heir ${heir} died; your realm has no heir.`
    case 'leftRealm':
      return `Your heir ${heir} is no longer of your realm; it has no heir.`
    case 'homeless':
      return `Your heir ${heir} lives in no city of your realm now; it has no heir.`
    case 'lent':
      return `Your heir ${heir} is lent out by a mercenary contract; your realm has no heir.`
    case 'allianceArmy':
      return `Your heir ${heir} went to the alliance army; your realm has no heir.`
    case 'becameLeader':
      return `Your heir ${heir} is your Leader now; your realm has no heir.`
  }
}
