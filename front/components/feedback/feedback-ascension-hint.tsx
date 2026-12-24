'use client'

import Link from 'next/link'
import { useI18n } from '@/app/i18n'

/** Points a roster report about a missing ascension to the "Request ascension" button. */
export default function FeedbackAscensionHint({ onLeave }: Readonly<{ onLeave?: () => void }>) {
  const { t } = useI18n()

  return (
    <p
      className='rounded-md bg-muted p-2 text-xs text-muted-foreground'
      data-cy='feedback-ascension-hint'
    >
      {t.feedback.ascensionHint}{' '}
      <Link
        href='/game/account'
        onClick={onLeave}
        className='underline underline-offset-2 hover:text-foreground'
        data-cy='feedback-ascension-hint-link'
      >
        {t.feedback.ascensionHintLink}
      </Link>
    </p>
  )
}
