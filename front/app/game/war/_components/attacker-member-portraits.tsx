'use client'

import ChampionPortrait from '@/components/champion-portrait'
import SupportPortrait from './support-portrait'
import SynergyPopover from './synergy-popover'
import { WarMode } from './war-types'
import { slotKey, type WarPlacement, type WarPrefight, type WarSynergy } from '@/app/services/war'
import { useWar } from '@/app/contexts/war-context'

interface AttackerMemberPortraitsProps {
  nodePortraits: WarPlacement[]
  synergyOnly: WarSynergy[]
  prefightOnly: WarPrefight[]
  slots: number
}

/** Node attackers (clickable for synergy), synergy-only, prefight-only, then empty slots up to the cap. */
export default function AttackerMemberPortraits({
  nodePortraits,
  synergyOnly,
  prefightOnly,
  slots,
}: Readonly<AttackerMemberPortraitsProps>) {
  const { warMode, isMapReadOnly } = useWar()
  const empty = Math.max(0, slots - nodePortraits.length - synergyOnly.length - prefightOnly.length)

  return (
    <div className='flex items-center gap-0.5'>
      {nodePortraits.map((placement) =>
        warMode === WarMode.Attackers ? (
          <SynergyPopover
            key={placement.attacker_champion_user_id}
            championUserId={placement.attacker_champion_user_id!}
            championId={placement.attacker_champion_id ?? ''}
            gameAccountId={placement.attacker_game_account_id ?? ''}
            championName={placement.attacker_champion_name ?? ''}
            imageUrl={placement.attacker_image_url}
            championClass={placement.attacker_champion_class}
            rarity={placement.attacker_rarity ?? ''}
            size={35}
            attackPreference={placement.attacker_attack_preference ?? undefined}
            ascension={placement.attacker_ascension ?? 0}
            is_saga_attacker={placement.attacker_is_saga_attacker ?? false}
            is_saga_defender={placement.attacker_is_saga_defender ?? false}
            canManage={!isMapReadOnly}
          />
        ) : (
          <ChampionPortrait
            key={placement.attacker_champion_user_id}
            imageUrl={placement.attacker_image_url}
            championClass={placement.attacker_champion_class}
            name={placement.attacker_champion_name ?? ''}
            rarity={placement.attacker_rarity ?? ''}
            size={35}
            attackPreference={placement.attacker_attack_preference ?? undefined}
            ascension={placement.attacker_ascension ?? 0}
            is_saga_attacker={placement.attacker_is_saga_attacker ?? false}
            is_saga_defender={placement.attacker_is_saga_defender ?? false}
            sagaMode='attacker'
          />
        )
      )}
      {synergyOnly.map((s) => (
        <SupportPortrait
          key={s.id}
          entry={s}
          mode='synergy'
        />
      ))}
      {prefightOnly.map((p) => (
        <SupportPortrait
          key={slotKey(p)}
          entry={p}
          mode='prefight'
        />
      ))}
      {Array.from({ length: empty }, (_, i) => (
        <div
          key={`empty-${i}`}
          className='size-[35px] rounded-md border border-dashed border-muted-foreground/40'
        />
      ))}
    </div>
  )
}
