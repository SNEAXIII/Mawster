'use client'

import { MessageSquare } from 'lucide-react'
import { useI18n } from '@/app/i18n'
import { Button } from '@/components/ui/button'
import { SidebarMenuButton } from '@/components/ui/sidebar'
import { useFeedbackDialog } from './feedback-dialog-provider'

/** "Give feedback": a sidebar row on desktop, an icon in the mobile bar. */
export default function FeedbackNavEntry({ variant }: Readonly<{ variant: 'menu' | 'icon' }>) {
  const { t } = useI18n()
  const { openFeedback } = useFeedbackDialog()
  const label = t.nav.feedback

  if (variant === 'menu') {
    return (
      <SidebarMenuButton
        onClick={() => openFeedback()}
        tooltip={label}
        data-cy='feedback-nav-entry'
      >
        <MessageSquare />
        <span>{label}</span>
      </SidebarMenuButton>
    )
  }
  return (
    <Button
      variant='ghost'
      onClick={() => openFeedback()}
      aria-label={label}
      data-cy='feedback-nav-entry'
      className='h-10 min-w-10 shrink-0 p-2 text-muted-foreground hover:bg-transparent hover:text-foreground'
    >
      <MessageSquare />
    </Button>
  )
}
