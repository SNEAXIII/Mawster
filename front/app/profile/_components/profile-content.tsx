'use client'

import { FullPageSpinner } from '@/components/full-page-spinner'
import { useRequiredSession } from '@/hooks/use-required-session'
import { useI18n } from '@/app/i18n'
import { useTabParam } from '@/hooks/use-tab-param'
import TabBar, { type TabItem } from '@/components/tab-bar'
import { PageContainer } from '@/components/page-container'
import GameAccountsSection from '@/components/profile/game-accounts-section'
import { ProfileHeader } from './profile-header'
import { AccountInfoCard } from './account-info-card'
import { SignOutButton } from './sign-out-button'
import { ProfileStatsTab } from './statistics/profile-stats-tab'

type ProfileTab = 'infos' | 'stats'
const PROFILE_TABS: readonly ProfileTab[] = ['infos', 'stats']

export default function ProfileContent() {
  const { user, status } = useRequiredSession()
  const { t } = useI18n()

  const [activeTab, setActiveTab] = useTabParam(PROFILE_TABS, 'infos')

  if (status === 'loading') {
    return <FullPageSpinner />
  }

  const s = t.profile.statistics
  const tabs: TabItem<ProfileTab>[] = [
    { value: 'infos', label: s.tabInfos, cy: 'profile-tab-infos' },
    { value: 'stats', label: s.tabStats, cy: 'profile-tab-stats' },
  ]

  return (
    <PageContainer
      stack
      className='max-w-5xl mx-auto'
    >
      <TabBar
        tabs={tabs}
        value={activeTab}
        onChange={setActiveTab}
      />
      {activeTab === 'infos' && (
        <>
          <ProfileHeader
            name={user?.login}
            role={user?.role}
          />
          <div className='space-y-4 sm:space-y-6'>
            <AccountInfoCard
              name={user?.login}
              createdAt={user?.created_at}
            />
            <GameAccountsSection />
            <SignOutButton />
          </div>
        </>
      )}
      {activeTab === 'stats' && <ProfileStatsTab />}
    </PageContainer>
  )
}
