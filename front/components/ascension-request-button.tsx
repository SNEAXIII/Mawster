'use client'

import { type MouseEvent, useState } from 'react'
import { toast } from 'sonner'
import { FiFlag } from 'react-icons/fi'
import { useI18n } from '@/app/i18n'
import { cn } from '@/app/lib/utils'
import { Button } from '@/components/ui/button'
import { ConfirmationDialog } from '@/components/confirmation-dialog'
import { useRequestedAscensions } from '@/hooks/use-requested-ascensions'

interface AscensionRequestButtonProps {
  championId: string
  variant: 'icon' | 'text' | 'bar'
}

export default function AscensionRequestButton({
  championId,
  variant,
}: Readonly<AscensionRequestButtonProps>) {
  const { t } = useI18n()
  const { isRequested, request } = useRequestedAscensions()
  const [confirmOpen, setConfirmOpen] = useState(false)
  const requested = isRequested(championId)
  const { request: requestLabel, requested: requestedLabel } = t.champions.ascensionRequest
  const label = requested ? requestedLabel : requestLabel

  const onClick = (event: MouseEvent<HTMLButtonElement>) => {
    event.stopPropagation()
    setConfirmOpen(true)
  }

  const sendRequest = async () => {
    try {
      await request(championId)
      toast.success(t.champions.ascensionRequest.sent, { id: championId })
    } catch {
      toast.error(t.champions.ascensionRequest.error, { id: championId })
    }
  }

  const shared = {
    onClick,
    disabled: requested,
    title: label,
    'aria-label': label,
    'data-cy': 'ascension-request-button',
    'data-requested': requested ? 'true' : 'false',
  }

  const confirmDialog = (
    <ConfirmationDialog
      open={confirmOpen}
      onOpenChange={setConfirmOpen}
      title={t.champions.ascensionRequest.confirmTitle}
      description={t.champions.ascensionRequest.confirmDesc}
      onConfirm={() => void sendRequest()}
      confirmText={requestLabel}
    />
  )

  if (variant === 'icon') {
    return (
      <>
        <Button
          type='button'
          variant='ghost'
          size='icon'
          className='disabled:pointer-events-auto disabled:hover:bg-transparent'
          {...shared}
        >
          <FiFlag />
        </Button>
        {confirmDialog}
      </>
    )
  }

  const isBar = variant === 'bar'
  return (
    <>
      <button
        type='button'
        className={cn(
          'inline-flex items-center gap-1 rounded p-0.5 transition-colors enabled:hover:text-amber-300 disabled:opacity-50',
          isBar ? 'text-white/50' : 'text-xs text-muted-foreground'
        )}
        {...shared}
      >
        <FiFlag className='size-3.5' />
        {!isBar && label}
      </button>
      {confirmDialog}
    </>
  )
}
