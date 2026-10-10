-- The profile of whoever wrote the post a comment or reaction was made on, so their name and
-- picture in the feed open it. A person's (/in/…) or a company's (/company/…) page, without the
-- tracking parameters the actors add (?miniProfileUrn=…).
ALTER TABLE activities ADD COLUMN target_author_url TEXT;

-- Fill it in for the activities already collected, from the Apify item each was stored from,
-- cut at its "?": "https://www.linkedin.com/in/jane?miniProfileUrn=x" becomes
-- "https://www.linkedin.com/in/jane".
UPDATE activities
SET target_author_url = (
	SELECT CASE
		WHEN instr(url, '?') > 0 THEN substr(url, 1, instr(url, '?') - 1)
		ELSE url
	END
	FROM (SELECT json_extract(activities.raw, '$.post.author.linkedinUrl') AS url)
)
WHERE target_url IS NOT NULL;
