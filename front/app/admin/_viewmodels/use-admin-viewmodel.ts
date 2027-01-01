'use client'

import { redirect } from 'next/navigation'
import { useRequiredSession } from '@/hooks/use-required-session'
import { useTabParam } from '@/hooks/use-tab-param'

export enum AdminTab {
  Users = 'users',
  Champions = 'champions',
  Seasons = 'seasons',
  KnowledgeBase = 'knowledge-base',
  VisionImports = 'vision-imports',
  Logins = 'logins',
  Moderation = 'moderation',
  Audit = 'audit',
}

const ADMIN_TABS = Object.values(AdminTab)

interface UseAdminViewModelOptions {
  defaultTab?: AdminTab
}

export function useAdminViewModel({ defaultTab = AdminTab.Users }: UseAdminViewModelOptions = {}) {
  const { user, status } = useRequiredSession()
  // The route guard lets a page through when only the refresh token is left.
  if (user && user.role !== 'admin' && user.role !== 'super_admin') redirect('/')

  const [activeTab, setActiveTab] = useTabParam(ADMIN_TABS, defaultTab)

  return {
    user,
    status,
    activeTab,
    setActiveTab,
  }
}
