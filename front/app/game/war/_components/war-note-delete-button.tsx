'use client'

import { useState } from 'react'
import { FiTrash2 } from 'react-icons/fi'
import { useI18n } from '@/app/i18n'
import { ConfirmationDialog } from '@/components/confirmation-dialog'

type WarNoteDeleteButtonProps = Readonly<{
  nodeNumber: number
  /** The saved note, quoted in the dialog so the officer sees what goes. */
  note: string
  disabled: boolean
  onConfirm: () => void
}>

export default function WarNoteDeleteButton({
  nodeNumber,
  note,
  disabled,
  onConfirm,
}: WarNoteDeleteButtonProps) {
  const { t } = useI18n()
  const w = t.game.war
  const [open, setOpen] = useState(false)

  return (
    <>
      <button
        className='flex items-center justify-center gap-1 w-full text-xs py-1 px-2 rounded bg-destructive/10 text-destructive hover:bg-destructive/20 transition-colors disabled:opacity-40 disabled:cursor-not-allowed'
        data-cy='war-note-delete'
        disabled={disabled}
        onClick={() => setOpen(true)}
      >
        <FiTrash2 className='h-3 w-3' />
        {w.noteDelete}
      </button>
      <ConfirmationDialog
        open={open}
        onOpenChange={setOpen}
        title={w.noteDeleteConfirmTitle.replace('{node}', String(nodeNumber))}
        description={w.noteDeleteConfirmDesc}
        onConfirm={onConfirm}
        confirmText={w.noteDelete}
        variant='destructive'
        dataCy='war-note-delete-dialog'
      >
        <blockquote className='max-h-40 overflow-y-auto whitespace-pre-wrap break-words rounded border-l-2 border-destructive/60 bg-muted/40 px-3 py-2 text-left text-xs'>
          {note}
        </blockquote>
      </ConfirmationDialog>
    </>
  )
}
