'use client'

import { useI18n } from '@/app/i18n'
import TabBar, { type TabItem } from '@/components/tab-bar'
import { PageContainer } from '@/components/page-container'
import UsersPanel from './users-panel'
import ChampionsPanel from '@/app/admin/champions/_components/champions-panel'
import SeasonsPanel from './seasons-panel'
import KnowledgeBasePanel from './knowledge-base-panel'
import ModerationPanel from './moderation-panel'
import VisionStatsPanel from './vision-stats-panel'
import LoginStatsPanel from './login-stats-panel'
import AuditPanel from './audit-panel'
import { useAdminViewModel, AdminTab } from '../_viewmodels/use-admin-viewmodel'
import { useAdminAscensionRequests } from '../_viewmodels/use-admin-ascension-requests'
import { useUnreadFeedbackCount } from '../_viewmodels/use-admin-feedback'
import FeedbackPanel from './feedback/feedback-panel'

interface AdminContentProps {
  defaultTab?: AdminTab
}

export default function AdminContent({ defaultTab = AdminTab.Users }: Readonly<AdminContentProps>) {
  const vm = useAdminViewModel({ defaultTab })
  const ascensionRequests = useAdminAscensionRequests()
  const { t } = useI18n()
  const isSuperAdmin = vm.session?.user?.role === 'super_admin'
  const pendingRequests = ascensionRequests.requests.length
  const unreadFeedback = useUnreadFeedbackCount()

  const tabs: TabItem<AdminTab>[] = [
    { value: AdminTab.Users, label: t.nav.users },
    {
      value: AdminTab.Champions,
      label: pendingRequests > 0 ? `${t.nav.champions} (${pendingRequests})` : t.nav.champions,
    },
    { value: AdminTab.Seasons, label: t.nav.seasons },
    { value: AdminTab.KnowledgeBase, label: t.admin.knowledgeBase.tab },
    { value: AdminTab.VisionImports, label: t.admin.visionStats.tab },
    { value: AdminTab.Logins, label: t.admin.loginStats.tab },
    { value: AdminTab.Moderation, label: t.moderation.tab },
    {
      value: AdminTab.Feedback,
      label:
        unreadFeedback.count > 0
          ? `${t.admin.feedback.tab} (${unreadFeedback.count})`
          : t.admin.feedback.tab,
      cy: 'admin-tab-feedback',
    },
    ...(isSuperAdmin ? [{ value: AdminTab.Audit, label: t.admin.audit.tab }] : []),
  ]

  if (vm.status === 'loading') {
    return (
      <div className='flex items-center justify-center h-64'>
        <p className='text-muted-foreground'>{t.common.loading}</p>
      </div>
    )
  }

  return (
    <PageContainer stack>
      <TabBar
        tabs={tabs}
        value={vm.activeTab}
        onChange={vm.setActiveTab}
      />
      {vm.activeTab === AdminTab.Users && <UsersPanel currentUserRole={vm.session?.user?.role} />}
      {vm.activeTab === AdminTab.Champions && <ChampionsPanel requests={ascensionRequests} />}
      {vm.activeTab === AdminTab.Seasons && <SeasonsPanel />}
      {vm.activeTab === AdminTab.KnowledgeBase && <KnowledgeBasePanel />}
      {vm.activeTab === AdminTab.VisionImports && <VisionStatsPanel />}
      {vm.activeTab === AdminTab.Logins && <LoginStatsPanel />}
      {vm.activeTab === AdminTab.Moderation && <ModerationPanel />}
      {vm.activeTab === AdminTab.Feedback && (
        <FeedbackPanel onStatusChange={unreadFeedback.refresh} />
      )}
      {isSuperAdmin && vm.activeTab === AdminTab.Audit && <AuditPanel />}
    </PageContainer>
  )
}
