from fastapi import HTTPException
from starlette import status

FEEDBACK_MUTED = HTTPException(status.HTTP_403_FORBIDDEN, "You are muted and cannot send feedback")
FEEDBACK_DAILY_LIMIT = HTTPException(
    status.HTTP_429_TOO_MANY_REQUESTS, "Feedback limit reached, try again tomorrow"
)
FEEDBACK_PROMPT_NOT_DUE = HTTPException(status.HTTP_409_CONFLICT, "No such feedback prompt is due")
FEEDBACK_NOT_FOUND = HTTPException(status.HTTP_404_NOT_FOUND, "Feedback not found")
VISION_IMPORT_NOT_FOUND = HTTPException(status.HTTP_404_NOT_FOUND, "Import not found")

AREA_REQUIRED = "An area is required for this topic"
AREA_FORBIDDEN = "This topic takes no area"
SEASON_REQUIRED = "A season is required for this topic"
SEASON_FORBIDDEN = "This topic takes no season"
BODY_REQUIRED = "A message is required for this topic"
BODY_OR_RATING_REQUIRED = "Give at least one rating or a message"
RATINGS_FORBIDDEN = "Ratings are only asked by a feedback prompt"
