from enum import Enum


class FeedbackPromptKind(str, Enum):
    SEASON_END = "season_end"
    ONBOARDING_ARRIVED = "onboarding_arrived"
    ONBOARDING_STUCK = "onboarding_stuck"
