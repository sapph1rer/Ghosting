# Our dashboard: what it can and can't do

The people who run Ghosting have a dashboard at ghostrelay.link/desk. You should know what is in it, so here is all of it.

## In short

- It is for answering reports, naming who is on the team, and telling everybody something urgent.
- It has no list of users and no power over accounts. There is no such button, and the server has no such function behind it.
- The password alone opens nothing. The owner also has to say yes in their own Ghosting, on their own device.

## What it can do

| What | How it works |
|---|---|
| Read reports, answer, close and delete them | Only what somebody sent us with "Report a problem" or the form on this website. Your ID isn't in it unless you write it there |
| Give and take away the **dev** role | Needs that person's full Ghosting ID, which they have to give us, and a yes in the owner's app. A dev can read and answer reports |
| Show an announcement | The same text for everybody, with a start and an end of at most 90 days, at most five at a time. Needs a yes in the owner's app. It can be cancelled at any time |

## What it can't do

- Read chats, calls, pictures, files, groups or names. We don't have the keys. That is so with or without a dashboard.
- List or search users, or see who is online.
- Ban or delete an account, or change anything on your device. What we may do when somebody breaks the rules is in the [terms](/en/terms/), and it isn't done here.
- Send an announcement to one person or to some people. The app has no way to receive one.
- See who has read an announcement, or how many. Your app tells nobody.

## The dev tag

A **dev** tag beside a name means that Ghosting's owner has confirmed this account. It is signed with the owner's key, and your app checks the signature itself. A name or a picture can be copied; this tag can't. It isn't part of the name, so look for it next to the name and not in it.

People on the team never need your password, your recovery phrase or your chats. If somebody asks for them, it isn't us.

What the tag needs is public: for each person on the team a fingerprint (SHA-256) of their ID. Whoever knows an ID can check whether it is on the team, and nobody can read the ID from the list.

## Announcements

Your app asks for the signed list of announcements when it connects and every few minutes, without saying who you are. When there is one, it shows it once each time you open the app, until it ends. Turn on "Don't show this again" and it stays away. It appears only inside the app.

## How it is protected

- The login needs a name and a long password, of which the server keeps only a slow hash (Argon2id). Wrong tries have to wait longer and longer, up to an hour.
- Then the owner's app shows six digits that have to match the ones in the browser. Without a yes there, nothing opens.
- The keys that open reports and sign answers, tags and announcements stay in the app. The browser gets the reports from the app in envelopes our server can't open.
- Reloading the page keeps you logged in. The key to the envelopes is kept in that one browser tab, and forgotten when you log out or close it.
- After 15 minutes without the browser or the app, and after 12 hours in any case, the dashboard is locked.

## If somebody took over our server

With what is on the server they **couldn't** forge an announcement, a dev tag or an answer, nor read reports from the app that are waiting there.

They **could** hold these things back, and read what is written on the website's form from then on. They could also change the dashboard's page itself, and then read the reports that the owner opens in it and answer in their name. Giving a tag or announcing something would still need a yes in the owner's app, where the whole text is shown.

A flood larger than our line can make the server slow or unreachable. What a single address can do is limited, for the dashboard as for the rest.

## Check it yourself

All of it is in the [source](https://github.com/sapph1rer/Ghosting): `proto/src/desk.rs` is what is signed, `relay/src/dash.rs` the server's side, `engine/src/client/team.rs` the owner's app. How the keys work is in the [whitepaper](/en/whitepaper/).
