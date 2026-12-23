-- Every table but `user` (0001), dumped from Alembic head: the Python models stay the source of truth.

CREATE TYPE public.attackpreference AS ENUM (
    'PREFERRED',
    'NEUTRAL',
    'DETESTED'
);

CREATE TYPE public.fightstatus AS ENUM (
    'PENDING',
    'COMPLETED',
    'NOT_DONE'
);

CREATE TYPE public.invitationstatus AS ENUM (
    'PENDING',
    'ACCEPTED',
    'DECLINED'
);

CREATE TYPE public.invitationtype AS ENUM (
    'MEMBER',
    'VISITOR'
);

CREATE TYPE public.logineventkind AS ENUM (
    'LOGIN',
    'REFRESH'
);

CREATE TYPE public.notereportstatus AS ENUM (
    'PENDING',
    'RESOLVED',
    'DISMISSED'
);

CREATE TYPE public.seasonformat AS ENUM (
    'REGULAR',
    'BIG_THING'
);

CREATE TYPE public.seasonstatus AS ENUM (
    'UPCOMING',
    'ACTIVE',
    'ENDED'
);

CREATE TYPE public.visionimportstatus AS ENUM (
    'AWAITING_UPLOAD',
    'PENDING',
    'RUNNING',
    'DONE',
    'FAILED',
    'CONFIRMED',
    'CANCELLED'
);

CREATE TYPE public.visionjobstatus AS ENUM (
    'AWAITING_UPLOAD',
    'PENDING',
    'RUNNING',
    'DONE',
    'FAILED'
);

CREATE TYPE public.warboost AS ENUM (
    'POWER_START',
    'INVULNERABILITY',
    'REGENERATION'
);

CREATE TYPE public.warstatus AS ENUM (
    'ACTIVE',
    'ENDED'
);

CREATE TABLE public.admin_audit_entry (
    id uuid NOT NULL,
    created_at timestamp with time zone NOT NULL,
    user_id uuid,
    role public.role,
    method character varying NOT NULL,
    route character varying NOT NULL,
    status_code integer NOT NULL,
    details json
);

CREATE TABLE public.alliance (
    deleted_at timestamp with time zone,
    created_at timestamp with time zone NOT NULL,
    id uuid NOT NULL,
    name character varying(50) NOT NULL,
    tag character varying(5) NOT NULL,
    owner_id uuid NOT NULL,
    elo integer NOT NULL,
    tier integer NOT NULL
);

CREATE TABLE public.alliance_invitation (
    game_account_id uuid NOT NULL,
    created_at timestamp with time zone NOT NULL,
    alliance_id uuid NOT NULL,
    id uuid NOT NULL,
    invited_by_game_account_id uuid NOT NULL,
    status public.invitationstatus NOT NULL,
    type public.invitationtype NOT NULL,
    responded_at timestamp with time zone
);

CREATE TABLE public.alliance_officer (
    game_account_id uuid NOT NULL,
    alliance_id uuid NOT NULL,
    id uuid NOT NULL,
    assigned_at timestamp with time zone NOT NULL
);

CREATE TABLE public.alliance_strategist (
    game_account_id uuid NOT NULL,
    alliance_id uuid NOT NULL,
    id uuid NOT NULL,
    assigned_at timestamp with time zone NOT NULL
);

CREATE TABLE public.alliance_visitor (
    game_account_id uuid NOT NULL,
    alliance_id uuid NOT NULL,
    id uuid NOT NULL,
    visited_at timestamp with time zone NOT NULL
);

CREATE TABLE public.ascension_request (
    created_at timestamp with time zone NOT NULL,
    id uuid NOT NULL,
    champion_id uuid NOT NULL,
    requester_user_id uuid NOT NULL
);

CREATE TABLE public.champion (
    id uuid NOT NULL,
    name character varying(100) NOT NULL,
    champion_class character varying(20) NOT NULL,
    image_url character varying(500),
    is_7_stars_available boolean NOT NULL,
    is_ascendable boolean NOT NULL,
    has_prefight boolean NOT NULL,
    alias character varying(500)
);

CREATE TABLE public.champion_saga_role (
    id uuid NOT NULL,
    season_id uuid NOT NULL,
    champion_id uuid NOT NULL,
    is_saga_attacker boolean NOT NULL,
    is_saga_defender boolean NOT NULL
);

CREATE TABLE public.champion_user (
    game_account_id uuid NOT NULL,
    champion_id uuid NOT NULL,
    id uuid NOT NULL,
    stars integer NOT NULL,
    rank integer NOT NULL,
    signature integer NOT NULL,
    ascension integer NOT NULL,
    attack_preference public.attackpreference DEFAULT 'NEUTRAL'::public.attackpreference NOT NULL
);

CREATE TABLE public.defense_active_plan (
    alliance_id uuid NOT NULL,
    id uuid NOT NULL,
    battlegroup integer NOT NULL,
    format public.seasonformat NOT NULL,
    plan_id uuid NOT NULL
);

CREATE TABLE public.defense_plan (
    created_at timestamp with time zone NOT NULL,
    alliance_id uuid NOT NULL,
    id uuid NOT NULL,
    battlegroup integer NOT NULL,
    format public.seasonformat NOT NULL,
    name character varying(50) NOT NULL,
    source_template_id uuid
);

CREATE TABLE public.defense_plan_node (
    placed_by_id uuid,
    id uuid NOT NULL,
    plan_id uuid NOT NULL,
    node_number integer NOT NULL,
    champion_id uuid NOT NULL,
    champion_user_id uuid
);

CREATE TABLE public.defense_template (
    created_at timestamp with time zone NOT NULL,
    alliance_id uuid NOT NULL,
    id uuid NOT NULL,
    format public.seasonformat NOT NULL,
    name character varying(50) NOT NULL
);

CREATE TABLE public.defense_template_node (
    id uuid NOT NULL,
    template_id uuid NOT NULL,
    node_number integer NOT NULL,
    champion_id uuid NOT NULL
);

CREATE TABLE public.game_account (
    deleted_at timestamp with time zone,
    created_at timestamp with time zone NOT NULL,
    user_id uuid NOT NULL,
    id uuid NOT NULL,
    alliance_id uuid,
    alliance_group integer,
    game_pseudo character varying(16) NOT NULL,
    is_primary boolean NOT NULL
);

CREATE TABLE public.game_account_mastery (
    game_account_id uuid NOT NULL,
    id uuid NOT NULL,
    mastery_id uuid NOT NULL,
    unlocked integer NOT NULL,
    attack integer NOT NULL,
    defense integer NOT NULL
);

CREATE TABLE public.login_log (
    user_id uuid NOT NULL,
    id uuid NOT NULL,
    date_connexion timestamp with time zone NOT NULL,
    kind public.logineventkind DEFAULT 'LOGIN'::public.logineventkind NOT NULL
);

CREATE TABLE public.mastery (
    id uuid NOT NULL,
    name character varying(64) NOT NULL,
    max_value integer NOT NULL,
    "order" integer NOT NULL
);

CREATE TABLE public.note_report (
    created_at timestamp with time zone NOT NULL,
    id uuid NOT NULL,
    note_id uuid NOT NULL,
    reporter_game_account_id uuid NOT NULL,
    reason text,
    status public.notereportstatus NOT NULL,
    resolved_by_id uuid,
    resolved_at timestamp with time zone
);

CREATE TABLE public.requested_upgrade (
    created_at timestamp with time zone NOT NULL,
    champion_user_id uuid NOT NULL,
    id uuid NOT NULL,
    requester_game_account_id uuid NOT NULL,
    requested_stars integer NOT NULL,
    requested_rank integer NOT NULL,
    done_at timestamp with time zone
);

CREATE TABLE public.season (
    id uuid NOT NULL,
    number integer NOT NULL,
    status public.seasonstatus NOT NULL,
    format public.seasonformat NOT NULL
);

CREATE TABLE public.user_mute (
    created_at timestamp with time zone NOT NULL,
    user_id uuid NOT NULL,
    id uuid NOT NULL,
    reason text NOT NULL,
    muted_by_id uuid NOT NULL,
    expires_at timestamp with time zone,
    lifted_at timestamp with time zone,
    lifted_by_id uuid
);

CREATE TABLE public.user_warn (
    created_at timestamp with time zone NOT NULL,
    user_id uuid NOT NULL,
    id uuid NOT NULL,
    reason text NOT NULL,
    warned_by_id uuid NOT NULL
);

CREATE TABLE public.vision_correction (
    created_at timestamp with time zone NOT NULL,
    id uuid NOT NULL,
    import_id uuid NOT NULL,
    prediction_id uuid NOT NULL,
    field character varying(32) NOT NULL,
    predicted character varying(100),
    corrected character varying(100) NOT NULL
);

CREATE TABLE public.vision_import (
    game_account_id uuid NOT NULL,
    created_at timestamp with time zone NOT NULL,
    id uuid NOT NULL,
    status public.visionimportstatus NOT NULL,
    screens_total integer NOT NULL,
    screens_done integer NOT NULL,
    share_dataset boolean NOT NULL
);

CREATE TABLE public.vision_job (
    created_at timestamp with time zone NOT NULL,
    id uuid NOT NULL,
    import_id uuid NOT NULL,
    status public.visionjobstatus NOT NULL,
    object_key character varying(255) NOT NULL,
    filename character varying(255),
    result_key character varying(255),
    error character varying(512),
    attempts integer NOT NULL,
    missing_cells integer NOT NULL
);

CREATE TABLE public.vision_prediction (
    id uuid NOT NULL,
    job_id uuid NOT NULL,
    champion_name character varying(100),
    champion_class character varying(50),
    stars integer NOT NULL,
    rank integer NOT NULL,
    signature integer NOT NULL,
    ascension integer NOT NULL,
    confidence double precision NOT NULL,
    preview_left double precision,
    preview_right double precision,
    preview_top double precision,
    preview_bottom double precision
);

CREATE TABLE public.war (
    created_at timestamp with time zone NOT NULL,
    alliance_id uuid NOT NULL,
    season_id uuid,
    id uuid NOT NULL,
    opponent_name character varying(100) NOT NULL,
    status public.warstatus NOT NULL,
    created_by_id uuid NOT NULL,
    win boolean,
    opponent_deaths integer,
    elo_change integer,
    tier integer,
    snapshotted_at timestamp with time zone
);

CREATE TABLE public.war_ban (
    champion_id uuid NOT NULL,
    id uuid NOT NULL,
    war_id uuid NOT NULL
);

CREATE TABLE public.war_defense_placement (
    battlegroup integer NOT NULL,
    node_number integer NOT NULL,
    war_id uuid NOT NULL,
    created_at timestamp with time zone NOT NULL,
    champion_id uuid NOT NULL,
    placed_by_id uuid,
    id uuid NOT NULL,
    stars integer NOT NULL,
    rank integer NOT NULL,
    ascension integer NOT NULL,
    attacker_champion_user_id uuid,
    assist_champion_user_id uuid,
    ko_count integer NOT NULL,
    war_boost public.warboost,
    has_defense_boost boolean NOT NULL,
    has_power_boost boolean NOT NULL,
    has_specials_boost boolean NOT NULL,
    is_planning_error boolean NOT NULL,
    assist_ko_count integer DEFAULT 0 NOT NULL,
    fight_status public.fightstatus DEFAULT 'PENDING'::public.fightstatus NOT NULL
);

CREATE TABLE public.war_fight_note (
    deleted_at timestamp with time zone,
    battlegroup integer NOT NULL,
    node_number integer NOT NULL,
    war_id uuid NOT NULL,
    created_at timestamp with time zone NOT NULL,
    alliance_id uuid NOT NULL,
    created_by_game_account_id uuid NOT NULL,
    updated_by_game_account_id uuid NOT NULL,
    id uuid NOT NULL,
    war_defense_placement_id uuid,
    content text NOT NULL,
    updated_at timestamp with time zone NOT NULL,
    war_fight_record_id uuid,
    whitelisted_at timestamp with time zone,
    whitelisted_by_id uuid,
    deleted_by_id uuid
);

CREATE TABLE public.war_fight_note_revision (
    id uuid NOT NULL,
    note_id uuid NOT NULL,
    content text NOT NULL,
    edited_by_game_account_id uuid,
    edited_by_user_id uuid,
    is_deletion boolean NOT NULL,
    edited_at timestamp with time zone NOT NULL
);

CREATE TABLE public.war_fight_record (
    created_at timestamp with time zone NOT NULL,
    id uuid NOT NULL,
    war_defense_placement_id uuid NOT NULL,
    rank integer NOT NULL,
    ascension integer NOT NULL
);

CREATE TABLE public.war_fight_record_import (
    created_at timestamp with time zone NOT NULL,
    champion_id uuid NOT NULL,
    alliance_id uuid NOT NULL,
    season_id uuid,
    defender_champion_id uuid NOT NULL,
    id uuid NOT NULL,
    node_number integer NOT NULL,
    ko_count integer NOT NULL,
    imported_by_id uuid NOT NULL
);

CREATE TABLE public.war_prefight_attacker (
    war_id uuid NOT NULL,
    game_account_id uuid NOT NULL,
    created_at timestamp with time zone NOT NULL,
    champion_id uuid NOT NULL,
    id uuid NOT NULL,
    battlegroup integer NOT NULL,
    champion_user_id uuid,
    target_node_number integer NOT NULL
);

CREATE TABLE public.war_ready_battlegroup (
    war_id uuid NOT NULL,
    id uuid NOT NULL,
    battlegroup integer NOT NULL
);

CREATE TABLE public.war_synergy_attacker (
    war_id uuid NOT NULL,
    game_account_id uuid NOT NULL,
    created_at timestamp with time zone NOT NULL,
    champion_id uuid NOT NULL,
    id uuid NOT NULL,
    battlegroup integer NOT NULL,
    champion_user_id uuid,
    target_champion_user_id uuid NOT NULL
);

ALTER TABLE ONLY public.admin_audit_entry
    ADD CONSTRAINT admin_audit_entry_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.alliance_invitation
    ADD CONSTRAINT alliance_invitation_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.alliance_officer
    ADD CONSTRAINT alliance_officer_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.alliance
    ADD CONSTRAINT alliance_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.alliance_strategist
    ADD CONSTRAINT alliance_strategist_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.alliance_visitor
    ADD CONSTRAINT alliance_visitor_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.ascension_request
    ADD CONSTRAINT ascension_request_champion_id_key UNIQUE (champion_id);

ALTER TABLE ONLY public.ascension_request
    ADD CONSTRAINT ascension_request_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.champion
    ADD CONSTRAINT champion_name_key UNIQUE (name);

ALTER TABLE ONLY public.champion
    ADD CONSTRAINT champion_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.champion_saga_role
    ADD CONSTRAINT champion_saga_role_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.champion_user
    ADD CONSTRAINT champion_user_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.defense_active_plan
    ADD CONSTRAINT defense_active_plan_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.defense_active_plan
    ADD CONSTRAINT defense_active_plan_plan_id_key UNIQUE (plan_id);

ALTER TABLE ONLY public.defense_plan_node
    ADD CONSTRAINT defense_plan_node_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.defense_plan
    ADD CONSTRAINT defense_plan_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.defense_template_node
    ADD CONSTRAINT defense_template_node_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.defense_template
    ADD CONSTRAINT defense_template_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.game_account_mastery
    ADD CONSTRAINT game_account_mastery_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.game_account
    ADD CONSTRAINT game_account_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.login_log
    ADD CONSTRAINT login_log_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.mastery
    ADD CONSTRAINT mastery_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.note_report
    ADD CONSTRAINT note_report_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.requested_upgrade
    ADD CONSTRAINT requested_upgrade_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.season
    ADD CONSTRAINT season_number_key UNIQUE (number);

ALTER TABLE ONLY public.season
    ADD CONSTRAINT season_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.game_account_mastery
    ADD CONSTRAINT uq_account_mastery UNIQUE (game_account_id, mastery_id);

ALTER TABLE ONLY public.defense_active_plan
    ADD CONSTRAINT uq_defense_active_plan UNIQUE (alliance_id, battlegroup, format);

ALTER TABLE ONLY public.defense_plan_node
    ADD CONSTRAINT uq_defense_plan_champion UNIQUE (plan_id, champion_id);

ALTER TABLE ONLY public.defense_plan
    ADD CONSTRAINT uq_defense_plan_name UNIQUE (alliance_id, battlegroup, format, name);

ALTER TABLE ONLY public.defense_plan_node
    ADD CONSTRAINT uq_defense_plan_node UNIQUE (plan_id, node_number);

ALTER TABLE ONLY public.defense_template_node
    ADD CONSTRAINT uq_defense_template_champion UNIQUE (template_id, champion_id);

ALTER TABLE ONLY public.defense_template
    ADD CONSTRAINT uq_defense_template_name UNIQUE (alliance_id, format, name);

ALTER TABLE ONLY public.defense_template_node
    ADD CONSTRAINT uq_defense_template_node UNIQUE (template_id, node_number);

ALTER TABLE ONLY public.champion_saga_role
    ADD CONSTRAINT uq_saga_season_champion UNIQUE (season_id, champion_id);

ALTER TABLE ONLY public.war_ban
    ADD CONSTRAINT uq_war_ban_champion UNIQUE (war_id, champion_id);

ALTER TABLE ONLY public.war_defense_placement
    ADD CONSTRAINT uq_war_defense_node UNIQUE (war_id, battlegroup, node_number);

ALTER TABLE ONLY public.war_fight_note
    ADD CONSTRAINT uq_war_fight_note_node UNIQUE (war_id, battlegroup, node_number);

ALTER TABLE ONLY public.war_prefight_attacker
    ADD CONSTRAINT uq_war_prefight_champion_node UNIQUE (war_id, battlegroup, game_account_id, champion_id, target_node_number);

ALTER TABLE ONLY public.war_ready_battlegroup
    ADD CONSTRAINT uq_war_ready_battlegroup UNIQUE (war_id, battlegroup);

ALTER TABLE ONLY public.war_synergy_attacker
    ADD CONSTRAINT uq_war_synergy_champion UNIQUE (war_id, battlegroup, game_account_id, champion_id);

ALTER TABLE ONLY public.user_mute
    ADD CONSTRAINT user_mute_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.user_warn
    ADD CONSTRAINT user_warn_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.vision_correction
    ADD CONSTRAINT vision_correction_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.vision_import
    ADD CONSTRAINT vision_import_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.vision_job
    ADD CONSTRAINT vision_job_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.vision_prediction
    ADD CONSTRAINT vision_prediction_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.war_ban
    ADD CONSTRAINT war_ban_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.war_defense_placement
    ADD CONSTRAINT war_defense_placement_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.war_fight_note
    ADD CONSTRAINT war_fight_note_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.war_fight_note_revision
    ADD CONSTRAINT war_fight_note_revision_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.war_fight_record_import
    ADD CONSTRAINT war_fight_record_import_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.war_fight_record
    ADD CONSTRAINT war_fight_record_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.war_fight_record
    ADD CONSTRAINT war_fight_record_war_defense_placement_id_key UNIQUE (war_defense_placement_id);

ALTER TABLE ONLY public.war
    ADD CONSTRAINT war_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.war_prefight_attacker
    ADD CONSTRAINT war_prefight_attacker_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.war_ready_battlegroup
    ADD CONSTRAINT war_ready_battlegroup_pkey PRIMARY KEY (id);

ALTER TABLE ONLY public.war_synergy_attacker
    ADD CONSTRAINT war_synergy_attacker_pkey PRIMARY KEY (id);

CREATE INDEX ix_admin_audit_entry_created_at ON public.admin_audit_entry USING btree (created_at);

CREATE INDEX ix_admin_audit_entry_route ON public.admin_audit_entry USING btree (route);

CREATE INDEX ix_admin_audit_entry_user_id ON public.admin_audit_entry USING btree (user_id);

CREATE INDEX ix_alliance_invitation_alliance_id ON public.alliance_invitation USING btree (alliance_id);

CREATE INDEX ix_alliance_invitation_game_account_id ON public.alliance_invitation USING btree (game_account_id);

CREATE INDEX ix_alliance_invitation_invited_by_game_account_id ON public.alliance_invitation USING btree (invited_by_game_account_id);

CREATE INDEX ix_alliance_officer_alliance_id ON public.alliance_officer USING btree (alliance_id);

CREATE INDEX ix_alliance_officer_game_account_id ON public.alliance_officer USING btree (game_account_id);

CREATE INDEX ix_alliance_owner_id ON public.alliance USING btree (owner_id);

CREATE INDEX ix_alliance_strategist_alliance_id ON public.alliance_strategist USING btree (alliance_id);

CREATE INDEX ix_alliance_strategist_game_account_id ON public.alliance_strategist USING btree (game_account_id);

CREATE INDEX ix_alliance_visitor_alliance_id ON public.alliance_visitor USING btree (alliance_id);

CREATE INDEX ix_alliance_visitor_game_account_id ON public.alliance_visitor USING btree (game_account_id);

CREATE INDEX ix_ascension_request_requester_user_id ON public.ascension_request USING btree (requester_user_id);

CREATE INDEX ix_champion_saga_role_champion_id ON public.champion_saga_role USING btree (champion_id);

CREATE INDEX ix_champion_saga_role_season_id ON public.champion_saga_role USING btree (season_id);

CREATE INDEX ix_champion_user_champion_id ON public.champion_user USING btree (champion_id);

CREATE INDEX ix_champion_user_game_account_id ON public.champion_user USING btree (game_account_id);

CREATE INDEX ix_defense_plan_node_champion_id ON public.defense_plan_node USING btree (champion_id);

CREATE INDEX ix_defense_plan_node_champion_user_id ON public.defense_plan_node USING btree (champion_user_id);

CREATE INDEX ix_defense_plan_node_placed_by_id ON public.defense_plan_node USING btree (placed_by_id);

CREATE INDEX ix_defense_plan_source_template_id ON public.defense_plan USING btree (source_template_id);

CREATE INDEX ix_defense_template_node_champion_id ON public.defense_template_node USING btree (champion_id);

CREATE INDEX ix_game_account_alliance_id ON public.game_account USING btree (alliance_id);

CREATE INDEX ix_game_account_mastery_mastery_id ON public.game_account_mastery USING btree (mastery_id);

CREATE INDEX ix_game_account_user_id ON public.game_account USING btree (user_id);

CREATE INDEX ix_login_log_user_id ON public.login_log USING btree (user_id);

CREATE INDEX ix_note_report_note_id ON public.note_report USING btree (note_id);

CREATE INDEX ix_note_report_reporter_game_account_id ON public.note_report USING btree (reporter_game_account_id);

CREATE INDEX ix_note_report_resolved_by_id ON public.note_report USING btree (resolved_by_id);

CREATE INDEX ix_requested_upgrade_champion_user_id ON public.requested_upgrade USING btree (champion_user_id);

CREATE INDEX ix_requested_upgrade_requester_game_account_id ON public.requested_upgrade USING btree (requester_game_account_id);

CREATE INDEX ix_user_mute_lifted_by_id ON public.user_mute USING btree (lifted_by_id);

CREATE INDEX ix_user_mute_muted_by_id ON public.user_mute USING btree (muted_by_id);

CREATE INDEX ix_user_mute_user_id ON public.user_mute USING btree (user_id);

CREATE INDEX ix_user_warn_user_id ON public.user_warn USING btree (user_id);

CREATE INDEX ix_user_warn_warned_by_id ON public.user_warn USING btree (warned_by_id);

CREATE INDEX ix_vision_correction_import_id ON public.vision_correction USING btree (import_id);

CREATE INDEX ix_vision_correction_prediction_id ON public.vision_correction USING btree (prediction_id);

CREATE INDEX ix_vision_import_game_account_id ON public.vision_import USING btree (game_account_id);

CREATE INDEX ix_vision_job_import_id ON public.vision_job USING btree (import_id);

CREATE INDEX ix_vision_prediction_job_id ON public.vision_prediction USING btree (job_id);

CREATE INDEX ix_war_alliance_id ON public.war USING btree (alliance_id);

CREATE INDEX ix_war_ban_champion_id ON public.war_ban USING btree (champion_id);

CREATE INDEX ix_war_ban_war_id ON public.war_ban USING btree (war_id);

CREATE INDEX ix_war_created_by_id ON public.war USING btree (created_by_id);

CREATE INDEX ix_war_defense_placement_assist_champion_user_id ON public.war_defense_placement USING btree (assist_champion_user_id);

CREATE INDEX ix_war_defense_placement_attacker_champion_user_id ON public.war_defense_placement USING btree (attacker_champion_user_id);

CREATE INDEX ix_war_defense_placement_champion_id ON public.war_defense_placement USING btree (champion_id);

CREATE INDEX ix_war_defense_placement_placed_by_id ON public.war_defense_placement USING btree (placed_by_id);

CREATE INDEX ix_war_fight_note_alliance_id ON public.war_fight_note USING btree (alliance_id);

CREATE INDEX ix_war_fight_note_created_by_game_account_id ON public.war_fight_note USING btree (created_by_game_account_id);

CREATE INDEX ix_war_fight_note_deleted_by_id ON public.war_fight_note USING btree (deleted_by_id);

CREATE INDEX ix_war_fight_note_revision_edited_by_game_account_id ON public.war_fight_note_revision USING btree (edited_by_game_account_id);

CREATE INDEX ix_war_fight_note_revision_edited_by_user_id ON public.war_fight_note_revision USING btree (edited_by_user_id);

CREATE INDEX ix_war_fight_note_revision_note_id ON public.war_fight_note_revision USING btree (note_id);

CREATE INDEX ix_war_fight_note_updated_by_game_account_id ON public.war_fight_note USING btree (updated_by_game_account_id);

CREATE INDEX ix_war_fight_note_war_defense_placement_id ON public.war_fight_note USING btree (war_defense_placement_id);

CREATE INDEX ix_war_fight_note_war_fight_record_id ON public.war_fight_note USING btree (war_fight_record_id);

CREATE INDEX ix_war_fight_note_whitelisted_by_id ON public.war_fight_note USING btree (whitelisted_by_id);

CREATE INDEX ix_war_fight_record_import_alliance_id ON public.war_fight_record_import USING btree (alliance_id);

CREATE INDEX ix_war_fight_record_import_champion_id ON public.war_fight_record_import USING btree (champion_id);

CREATE INDEX ix_war_fight_record_import_defender_champion_id ON public.war_fight_record_import USING btree (defender_champion_id);

CREATE INDEX ix_war_fight_record_import_imported_by_id ON public.war_fight_record_import USING btree (imported_by_id);

CREATE INDEX ix_war_fight_record_import_season_id ON public.war_fight_record_import USING btree (season_id);

CREATE INDEX ix_war_prefight_attacker_champion_id ON public.war_prefight_attacker USING btree (champion_id);

CREATE INDEX ix_war_prefight_attacker_champion_user_id ON public.war_prefight_attacker USING btree (champion_user_id);

CREATE INDEX ix_war_prefight_attacker_game_account_id ON public.war_prefight_attacker USING btree (game_account_id);

CREATE INDEX ix_war_season_id ON public.war USING btree (season_id);

CREATE INDEX ix_war_synergy_attacker_champion_id ON public.war_synergy_attacker USING btree (champion_id);

CREATE INDEX ix_war_synergy_attacker_champion_user_id ON public.war_synergy_attacker USING btree (champion_user_id);

CREATE INDEX ix_war_synergy_attacker_game_account_id ON public.war_synergy_attacker USING btree (game_account_id);

CREATE INDEX ix_war_synergy_attacker_target_champion_user_id ON public.war_synergy_attacker USING btree (target_champion_user_id);

ALTER TABLE ONLY public.admin_audit_entry
    ADD CONSTRAINT admin_audit_entry_user_id_fkey FOREIGN KEY (user_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.alliance_invitation
    ADD CONSTRAINT alliance_invitation_alliance_id_fkey FOREIGN KEY (alliance_id) REFERENCES public.alliance(id);

ALTER TABLE ONLY public.alliance_invitation
    ADD CONSTRAINT alliance_invitation_game_account_id_fkey FOREIGN KEY (game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.alliance_invitation
    ADD CONSTRAINT alliance_invitation_invited_by_game_account_id_fkey FOREIGN KEY (invited_by_game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.alliance_officer
    ADD CONSTRAINT alliance_officer_alliance_id_fkey FOREIGN KEY (alliance_id) REFERENCES public.alliance(id);

ALTER TABLE ONLY public.alliance_officer
    ADD CONSTRAINT alliance_officer_game_account_id_fkey FOREIGN KEY (game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.alliance
    ADD CONSTRAINT alliance_owner_id_fkey FOREIGN KEY (owner_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.alliance_strategist
    ADD CONSTRAINT alliance_strategist_alliance_id_fkey FOREIGN KEY (alliance_id) REFERENCES public.alliance(id);

ALTER TABLE ONLY public.alliance_strategist
    ADD CONSTRAINT alliance_strategist_game_account_id_fkey FOREIGN KEY (game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.alliance_visitor
    ADD CONSTRAINT alliance_visitor_alliance_id_fkey FOREIGN KEY (alliance_id) REFERENCES public.alliance(id);

ALTER TABLE ONLY public.alliance_visitor
    ADD CONSTRAINT alliance_visitor_game_account_id_fkey FOREIGN KEY (game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.ascension_request
    ADD CONSTRAINT ascension_request_champion_id_fkey FOREIGN KEY (champion_id) REFERENCES public.champion(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.ascension_request
    ADD CONSTRAINT ascension_request_requester_user_id_fkey FOREIGN KEY (requester_user_id) REFERENCES public."user"(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.champion_saga_role
    ADD CONSTRAINT champion_saga_role_champion_id_fkey FOREIGN KEY (champion_id) REFERENCES public.champion(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.champion_saga_role
    ADD CONSTRAINT champion_saga_role_season_id_fkey FOREIGN KEY (season_id) REFERENCES public.season(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.champion_user
    ADD CONSTRAINT champion_user_champion_id_fkey FOREIGN KEY (champion_id) REFERENCES public.champion(id);

ALTER TABLE ONLY public.champion_user
    ADD CONSTRAINT champion_user_game_account_id_fkey FOREIGN KEY (game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.defense_active_plan
    ADD CONSTRAINT defense_active_plan_alliance_id_fkey FOREIGN KEY (alliance_id) REFERENCES public.alliance(id);

ALTER TABLE ONLY public.defense_active_plan
    ADD CONSTRAINT defense_active_plan_plan_id_fkey FOREIGN KEY (plan_id) REFERENCES public.defense_plan(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.defense_plan
    ADD CONSTRAINT defense_plan_alliance_id_fkey FOREIGN KEY (alliance_id) REFERENCES public.alliance(id);

ALTER TABLE ONLY public.defense_plan_node
    ADD CONSTRAINT defense_plan_node_champion_id_fkey FOREIGN KEY (champion_id) REFERENCES public.champion(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.defense_plan_node
    ADD CONSTRAINT defense_plan_node_champion_user_id_fkey FOREIGN KEY (champion_user_id) REFERENCES public.champion_user(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.defense_plan_node
    ADD CONSTRAINT defense_plan_node_placed_by_id_fkey FOREIGN KEY (placed_by_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.defense_plan_node
    ADD CONSTRAINT defense_plan_node_plan_id_fkey FOREIGN KEY (plan_id) REFERENCES public.defense_plan(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.defense_plan
    ADD CONSTRAINT defense_plan_source_template_id_fkey FOREIGN KEY (source_template_id) REFERENCES public.defense_template(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.defense_template
    ADD CONSTRAINT defense_template_alliance_id_fkey FOREIGN KEY (alliance_id) REFERENCES public.alliance(id);

ALTER TABLE ONLY public.defense_template_node
    ADD CONSTRAINT defense_template_node_champion_id_fkey FOREIGN KEY (champion_id) REFERENCES public.champion(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.defense_template_node
    ADD CONSTRAINT defense_template_node_template_id_fkey FOREIGN KEY (template_id) REFERENCES public.defense_template(id) ON DELETE CASCADE;

ALTER TABLE ONLY public.game_account
    ADD CONSTRAINT game_account_alliance_id_fkey FOREIGN KEY (alliance_id) REFERENCES public.alliance(id);

ALTER TABLE ONLY public.game_account_mastery
    ADD CONSTRAINT game_account_mastery_game_account_id_fkey FOREIGN KEY (game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.game_account_mastery
    ADD CONSTRAINT game_account_mastery_mastery_id_fkey FOREIGN KEY (mastery_id) REFERENCES public.mastery(id);

ALTER TABLE ONLY public.game_account
    ADD CONSTRAINT game_account_user_id_fkey FOREIGN KEY (user_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.login_log
    ADD CONSTRAINT login_log_user_id_fkey FOREIGN KEY (user_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.note_report
    ADD CONSTRAINT note_report_note_id_fkey FOREIGN KEY (note_id) REFERENCES public.war_fight_note(id);

ALTER TABLE ONLY public.note_report
    ADD CONSTRAINT note_report_reporter_game_account_id_fkey FOREIGN KEY (reporter_game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.note_report
    ADD CONSTRAINT note_report_resolved_by_id_fkey FOREIGN KEY (resolved_by_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.requested_upgrade
    ADD CONSTRAINT requested_upgrade_champion_user_id_fkey FOREIGN KEY (champion_user_id) REFERENCES public.champion_user(id);

ALTER TABLE ONLY public.requested_upgrade
    ADD CONSTRAINT requested_upgrade_requester_game_account_id_fkey FOREIGN KEY (requester_game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.user_mute
    ADD CONSTRAINT user_mute_lifted_by_id_fkey FOREIGN KEY (lifted_by_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.user_mute
    ADD CONSTRAINT user_mute_muted_by_id_fkey FOREIGN KEY (muted_by_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.user_mute
    ADD CONSTRAINT user_mute_user_id_fkey FOREIGN KEY (user_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.user_warn
    ADD CONSTRAINT user_warn_user_id_fkey FOREIGN KEY (user_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.user_warn
    ADD CONSTRAINT user_warn_warned_by_id_fkey FOREIGN KEY (warned_by_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.vision_correction
    ADD CONSTRAINT vision_correction_import_id_fkey FOREIGN KEY (import_id) REFERENCES public.vision_import(id);

ALTER TABLE ONLY public.vision_correction
    ADD CONSTRAINT vision_correction_prediction_id_fkey FOREIGN KEY (prediction_id) REFERENCES public.vision_prediction(id);

ALTER TABLE ONLY public.vision_import
    ADD CONSTRAINT vision_import_game_account_id_fkey FOREIGN KEY (game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.vision_job
    ADD CONSTRAINT vision_job_import_id_fkey FOREIGN KEY (import_id) REFERENCES public.vision_import(id);

ALTER TABLE ONLY public.vision_prediction
    ADD CONSTRAINT vision_prediction_job_id_fkey FOREIGN KEY (job_id) REFERENCES public.vision_job(id);

ALTER TABLE ONLY public.war
    ADD CONSTRAINT war_alliance_id_fkey FOREIGN KEY (alliance_id) REFERENCES public.alliance(id);

ALTER TABLE ONLY public.war_ban
    ADD CONSTRAINT war_ban_champion_id_fkey FOREIGN KEY (champion_id) REFERENCES public.champion(id);

ALTER TABLE ONLY public.war_ban
    ADD CONSTRAINT war_ban_war_id_fkey FOREIGN KEY (war_id) REFERENCES public.war(id);

ALTER TABLE ONLY public.war
    ADD CONSTRAINT war_created_by_id_fkey FOREIGN KEY (created_by_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.war_defense_placement
    ADD CONSTRAINT war_defense_placement_assist_champion_user_id_fkey FOREIGN KEY (assist_champion_user_id) REFERENCES public.champion_user(id);

ALTER TABLE ONLY public.war_defense_placement
    ADD CONSTRAINT war_defense_placement_attacker_champion_user_id_fkey FOREIGN KEY (attacker_champion_user_id) REFERENCES public.champion_user(id);

ALTER TABLE ONLY public.war_defense_placement
    ADD CONSTRAINT war_defense_placement_champion_id_fkey FOREIGN KEY (champion_id) REFERENCES public.champion(id);

ALTER TABLE ONLY public.war_defense_placement
    ADD CONSTRAINT war_defense_placement_placed_by_id_fkey FOREIGN KEY (placed_by_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.war_defense_placement
    ADD CONSTRAINT war_defense_placement_war_id_fkey FOREIGN KEY (war_id) REFERENCES public.war(id);

ALTER TABLE ONLY public.war_fight_note
    ADD CONSTRAINT war_fight_note_alliance_id_fkey FOREIGN KEY (alliance_id) REFERENCES public.alliance(id);

ALTER TABLE ONLY public.war_fight_note
    ADD CONSTRAINT war_fight_note_created_by_game_account_id_fkey FOREIGN KEY (created_by_game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.war_fight_note
    ADD CONSTRAINT war_fight_note_deleted_by_id_fkey FOREIGN KEY (deleted_by_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.war_fight_note_revision
    ADD CONSTRAINT war_fight_note_revision_edited_by_game_account_id_fkey FOREIGN KEY (edited_by_game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.war_fight_note_revision
    ADD CONSTRAINT war_fight_note_revision_edited_by_user_id_fkey FOREIGN KEY (edited_by_user_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.war_fight_note_revision
    ADD CONSTRAINT war_fight_note_revision_note_id_fkey FOREIGN KEY (note_id) REFERENCES public.war_fight_note(id);

ALTER TABLE ONLY public.war_fight_note
    ADD CONSTRAINT war_fight_note_updated_by_game_account_id_fkey FOREIGN KEY (updated_by_game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.war_fight_note
    ADD CONSTRAINT war_fight_note_war_defense_placement_id_fkey FOREIGN KEY (war_defense_placement_id) REFERENCES public.war_defense_placement(id) ON DELETE SET NULL;

ALTER TABLE ONLY public.war_fight_note
    ADD CONSTRAINT war_fight_note_war_fight_record_id_fkey FOREIGN KEY (war_fight_record_id) REFERENCES public.war_fight_record(id);

ALTER TABLE ONLY public.war_fight_note
    ADD CONSTRAINT war_fight_note_war_id_fkey FOREIGN KEY (war_id) REFERENCES public.war(id);

ALTER TABLE ONLY public.war_fight_note
    ADD CONSTRAINT war_fight_note_whitelisted_by_id_fkey FOREIGN KEY (whitelisted_by_id) REFERENCES public."user"(id);

ALTER TABLE ONLY public.war_fight_record_import
    ADD CONSTRAINT war_fight_record_import_alliance_id_fkey FOREIGN KEY (alliance_id) REFERENCES public.alliance(id);

ALTER TABLE ONLY public.war_fight_record_import
    ADD CONSTRAINT war_fight_record_import_champion_id_fkey FOREIGN KEY (champion_id) REFERENCES public.champion(id);

ALTER TABLE ONLY public.war_fight_record_import
    ADD CONSTRAINT war_fight_record_import_defender_champion_id_fkey FOREIGN KEY (defender_champion_id) REFERENCES public.champion(id);

ALTER TABLE ONLY public.war_fight_record_import
    ADD CONSTRAINT war_fight_record_import_imported_by_id_fkey FOREIGN KEY (imported_by_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.war_fight_record_import
    ADD CONSTRAINT war_fight_record_import_season_id_fkey FOREIGN KEY (season_id) REFERENCES public.season(id);

ALTER TABLE ONLY public.war_fight_record
    ADD CONSTRAINT war_fight_record_war_defense_placement_id_fkey FOREIGN KEY (war_defense_placement_id) REFERENCES public.war_defense_placement(id);

ALTER TABLE ONLY public.war_prefight_attacker
    ADD CONSTRAINT war_prefight_attacker_champion_id_fkey FOREIGN KEY (champion_id) REFERENCES public.champion(id);

ALTER TABLE ONLY public.war_prefight_attacker
    ADD CONSTRAINT war_prefight_attacker_champion_user_id_fkey FOREIGN KEY (champion_user_id) REFERENCES public.champion_user(id);

ALTER TABLE ONLY public.war_prefight_attacker
    ADD CONSTRAINT war_prefight_attacker_game_account_id_fkey FOREIGN KEY (game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.war_prefight_attacker
    ADD CONSTRAINT war_prefight_attacker_war_id_fkey FOREIGN KEY (war_id) REFERENCES public.war(id);

ALTER TABLE ONLY public.war_ready_battlegroup
    ADD CONSTRAINT war_ready_battlegroup_war_id_fkey FOREIGN KEY (war_id) REFERENCES public.war(id);

ALTER TABLE ONLY public.war
    ADD CONSTRAINT war_season_id_fkey FOREIGN KEY (season_id) REFERENCES public.season(id);

ALTER TABLE ONLY public.war_synergy_attacker
    ADD CONSTRAINT war_synergy_attacker_champion_id_fkey FOREIGN KEY (champion_id) REFERENCES public.champion(id);

ALTER TABLE ONLY public.war_synergy_attacker
    ADD CONSTRAINT war_synergy_attacker_champion_user_id_fkey FOREIGN KEY (champion_user_id) REFERENCES public.champion_user(id);

ALTER TABLE ONLY public.war_synergy_attacker
    ADD CONSTRAINT war_synergy_attacker_game_account_id_fkey FOREIGN KEY (game_account_id) REFERENCES public.game_account(id);

ALTER TABLE ONLY public.war_synergy_attacker
    ADD CONSTRAINT war_synergy_attacker_target_champion_user_id_fkey FOREIGN KEY (target_champion_user_id) REFERENCES public.champion_user(id);

ALTER TABLE ONLY public.war_synergy_attacker
    ADD CONSTRAINT war_synergy_attacker_war_id_fkey FOREIGN KEY (war_id) REFERENCES public.war(id);
