'use client'

import { memo } from 'react'
import { cn } from '@/app/lib/utils'
import ChampionPortrait from '@/components/champion-portrait'
import { type AttackPreference, type RosterEntry, shortenChampionName } from '@/app/services/roster'

interface RosterChampionCardProps {
  entry: RosterEntry
  readOnly?: boolean
  /** Opens the shared champion dialog; ignored on a read-only card */
  onOpen?: (entry: RosterEntry) => void
}

const NAME_STYLE: Record<AttackPreference, { className: string; dataCy?: string }> = {
  preferred: { className: 'text-yellow-400', dataCy: 'preferred-attacker-name' },
  detested: { className: 'text-red-500', dataCy: 'detested-attacker-name' },
  neutral: { className: 'text-foreground' },
}

function RosterChampionCard({
  entry,
  readOnly = false,
  onOpen,
}: Readonly<RosterChampionCardProps>) {
  const nameStyle = NAME_STYLE[entry.attack_preference]
  const cardClass =
    'relative mx-auto flex w-full max-w-21 flex-col items-center rounded-md bg-card/50 pt-0.5 transition-colors hover:bg-card'

  const content = (
    <>
      <div className='relative'>
        <ChampionPortrait
          imageUrl={entry.image_url}
          championClass={entry.champion_class}
          name={entry.champion_name}
          rarity={entry.rarity}
          size={56}
          box='frame'
          attackPreference={entry.attack_preference}
          ascension={entry.ascension}
          is_saga_attacker={entry.is_saga_attacker}
          is_saga_defender={entry.is_saga_defender}
          sagaMode='all'
        />

        {/* Signature, over the frame's bottom band */}
        <span
          className={cn(
            'absolute bottom-0 left-1/2 z-20 -translate-x-1/2 rounded-sm bg-black/75 px-1 text-[9px] leading-tight font-semibold tabular-nums',
            entry.signature > 0 ? 'text-amber-400' : 'text-muted-foreground'
          )}
          data-cy='champion-sig'
        >
          {entry.signature}
        </span>
      </div>

      {/* The badge image has no alt text: screen readers get the level here */}
      {entry.ascension > 0 && (
        <span
          className='sr-only'
          data-cy='champion-ascension'
        >
          A{entry.ascension}
        </span>
      )}

      {/* Name */}
      <p
        className={cn(
          'w-full truncate text-center text-[10px] leading-tight font-semibold',
          nameStyle.className
        )}
        title={entry.champion_name}
        data-cy={nameStyle.dataCy}
      >
        {shortenChampionName(entry.champion_name)}
      </p>
    </>
  )

  if (readOnly || !onOpen) {
    return (
      <div
        className={cardClass}
        data-cy={`champion-card-${entry.champion_name}`}
      >
        {content}
      </div>
    )
  }

  return (
    <button
      type='button'
      className={cn(cardClass, 'cursor-pointer focus-visible:ring-2 focus-visible:ring-ring')}
      onClick={() => onOpen(entry)}
      data-cy={`champion-card-${entry.champion_name}`}
    >
      {content}
    </button>
  )
}

// Memoised: a roster renders hundreds of these, and filtering by name re-runs on
// every keystroke while keeping the surviving entries' object identity.
export default memo(RosterChampionCard)
