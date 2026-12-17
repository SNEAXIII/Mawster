'use client'

import { useCallback } from 'react'
import { toast } from 'sonner'
import { useI18n } from '@/app/i18n'
import { useFeedbackDialog } from './feedback-dialog-provider'

/** After an AI Import the Player had to fix by hand, offers to report it; a low Score alone never does. */
export function useAiCorrectionPrompt() {
  const { t } = useI18n()
  const { openFeedback } = useFeedbackDialog()

  return useCallback(
    (importId: string, rows: readonly { corrected?: boolean; ignored?: boolean }[]) => {
      if (!rows.some((row) => row.corrected || row.ignored)) return
      toast(t.feedback.aiWrong, {
        id: `ai-correction-${importId}`,
        action: {
          label: t.feedback.reportLink,
          onClick: () =>
            openFeedback({ topic: 'bug', area: 'vision_import', visionImportId: importId }),
        },
      })
    },
    [t, openFeedback]
  )
}
