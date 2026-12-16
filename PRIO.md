# Priorities

Work is for now when it helps the people who use this repository's software
today. Agents apply this file before they file an issue and when they triage
one. The **Priorities** entry in the `## Factory` section of the root
`AGENTS.md` says what this repository adds, such as its stage or where its
user feedback is kept, and wins where the two differ.

## 1. Pull work from users

A problem is for now when someone met it:

- in a user's issue, mail, message, interview or feedback note;
- while the maintainer used the software day to day, and the issue or a reply
  says so;
- in production, where logs, errors or an incident show it happened to a real
  user;
- in our own work, when a task could not be finished and there was no way
  around it (`WORKFLOW.md`, Fix the factory).

It is also for now when the maintainer says in a reply to build it now, or
when a routine the maintainer scheduled files it, such as a `reach` issue.

An agent that finds a problem in code, a test, a changelog or a review has not
met it as a user. A request for something the software does not do yet is new
scope, which the Factory section's **Scope** bounds.

## 2. Avoid premature optimization

Unless someone met them, these wait:

- a bug an agent found that takes an unlikely edge case to happen, such as a
  rare input, a race or a corner of a format, and that exposes no security
  issue;
- protection against abuse, scale, cost or limits that nobody has reached;
- a rare setup, such as one time zone, one client or one mail format;
- a failure on a future date that a check or an alert will report on that day;
- a check, test or alert against a mistake nobody has made yet;
- a gap in our process that a fallback covered, such as a _before merge_ step
  in a pull request's `## Deploy`, until it happens a second time.

Work that is for now solves the case someone met, and the general case waits
until someone meets a second one.

## Always for now

Wherever these come from, an agent's own finding included:

- security: someone can read, change or delete what is not theirs, or take
  over an account;
- data loss: user data is lost or changed without the user asking;
- an outage: the software is down, or a step every user goes through is
  broken;
- legal: terms, a privacy policy or a license are broken, or personal data
  leaves our systems without a decision;
- a paying user is hit by it.

When you can't tell whether a finding is one of these, file it with no label
and let triage decide. When in doubt about anything else, don't file it.

## Where the rest goes

- **Not filed yet:** no issue. Where it came up, such as a pull request's
  description or a brief's Out of scope, one line names it as
  "Not now (`PRIO.md`)". A defect in a dependency is still recorded where the
  Factory section's **Issues** says, and code that works around it says why in
  a comment.
- **Filed:** triage closes it as not planned and says what would make it for
  now.
- **Waiting:** triage closes, as not planned, a `needs-info` issue that has
  had no human reply for 14 days since it started waiting, unless it is always
  for now, `urgent` or assigned. It started waiting with the latest of: the
  agent comment that asked its questions, the setting of its label, its
  reopening or the latest human reply.
- **Met later:** whoever has the evidence reopens the closed issue, removes its
  state label and comments who met it, so triage looks at it again.

## Examples

| Finding                                                           | Now?    | Why                                                                                              |
| ----------------------------------------------------------------- | ------- | ------------------------------------------------------------------------------------------------ |
| An agent sees times in a few rare time zones come out an hour off | Not now | A rare setup nobody met. For now when a user in those zones meets it.                            |
| An agent sees a parser fail on input no real client sends         | Not now | An unlikely edge case that exposes nothing: no issue, and the PR names it "Not now (`PRIO.md`)". |
| An agent sees one user's request can read another user's data     | Now     | Security, although an agent found it while doing other work.                                     |
| A user reports that a step every user goes through fails          | Now     | A user met it.                                                                                   |
