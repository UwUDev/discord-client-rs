# Discord Client Rest

A high-level Rust implementation of the Discord REST API, designed to provide a robust and efficient client-side interface to Discord's HTTP API.

This crate is for user accounts, bot accounts are not supported. It features:

- **Automatic ratelimit handling** for all REST requests
- **TLS impersonation** and **HTTP/2 (H2) mimicing** of Discord Phoenix to avoid detection
- QR code login
- HTTP or SOCKS5 proxies
- ~~Cloudflare clearance challenge solving~~ not required anymore
- Efficient handling of Discord's REST responses
- Captcha detection and handling
- Automatic headers generation for Discord's REST requests
- MFA Handling
- Ratelimit handling and queueing

## Usage

### Dependencies

Add this crate to your `Cargo.toml`:

```toml
[dependencies]
discord_client_rest = { git = "https://github.com/UwUDev/discord-client-rs" }
```

### Creating a client

```rust
let token = ...

let custom_api_version = None;
let custom_profile = None;
let client_session = None;
let proxy = None;

let client = RestClient::connect(
    token,
    custom_api_version,
    custom_profile,
    client_session,
    proxy,
)
.await
.unwrap();
```

### Using another Phoenix build

```rust
// all.json or build_info.json from phoenix-extractor
let profile = ClientProfile::from_file("all.json")?;

// or the newest linux build of a channel (Stable, Ptb, Canary, Development),
// refused if its TLS or HTTP/2 fingerprint differs from the lib
use discord_client_utils::Channel;
let profile = discord_client_utils::fetch_latest_linux_profile(Channel::Stable, None).await?;

// or by hand
let profile = ClientProfile {
    client_build_number: 678271,
    ..Default::default()
};

// share one session between the two clients
let session = ClientSession::with_profile(&profile);
let rest = RestClient::connect(
    token.clone(), None, Some(profile.clone()), Some(session.clone()), None,
).await?;
let gateway = GatewayClient::builder(token)
    .profile(profile)
    .client_session(session)
    .connect()
    .await?;
```

### QR code login

```rust
let client = SessionlessClient::connect(None, None, None, None, None, true).await?;
let mut auth = client.remote_auth().await?;
let token = loop {
    match auth.next_event().await? {
        RemoteAuthEvent::Code(url) => println!("show as QR code: {url}"),
        RemoteAuthEvent::Scanned(user) => println!("confirm on the phone, {}", user.username),
        RemoteAuthEvent::Token(token) => break token,
        RemoteAuthEvent::Cancelled => return Ok(()),
    }
};
```

### Proxy

`http://`, `socks5://` and `socks5h://`, with `user:password@` if needed. Give it to both clients, the QR code login uses the one of its `SessionlessClient`:

```rust
let proxy = "socks5h://user:password@127.0.0.1:1080";
let rest = RestClient::connect(token.clone(), None, None, None, Some(proxy.to_string())).await?;
let gateway = GatewayClient::builder(token).proxy(proxy).connect().await?;
```

### Captcha

A request that needs a captcha fails with `CaptchaRequiredError`. Solve it, then send the same request again:

```rust
if let Some(captcha) = error.downcast_ref::<CaptchaRequiredError>() {
    let key = solve(&captcha.captcha_sitekey, &captcha.captcha_rqdata);
    let props = RequestPropertiesBuilder::default()
        .solved_captcha(captcha.solved(key))
        .build()?;
}
```

### Window focus

`client_app_state` is `focused` by default. The session is shared, so this changes REST and gateway at once:

```rust
rest.client_session().set_app_state(AppState::Unfocused);
```

### getting API version and build number

```rust
println!("API Version: {}", client.api_version);

// Useful for the gateway client
println!("Build Number: {}", client.profile.client_build_number);
```

### Examples

- **[Channel](examples/channel.rs)**
- **[DM](examples/dm.rs)**
- **[Group](examples/group.rs)**
- **[Guild](examples/guild.rs)**
- **[Message](examples/message.rs)**
- **[Sessionless](examples/sessionless.rs)**
- **[Invite checker](examples/invite_checker.rs)**


### Making custom requests

```rust
let props = RequestPropertiesBuilder::default()
    // .context(...)
    // .solved_captcha(...)
    .build()?;

// any struct that implements Serialize can be the body
let body = MessageBuilder::default().content("Hello, world!").build()?;

// handles rate limits, the response type must implement Deserialize and Default
let message: Message = client
    .post("channels/1234567890/messages", Some(body), Some(props))
    .await?;
```

`put`, `patch` and `delete` work the same way. `get` takes query parameters instead of a body:

```rust
let query = HashMap::from([("limit".to_string(), "10".to_string())]);

let messages: Vec<Message> = client
    .get("channels/1234567890/messages", Some(query), None)
    .await?;
```

## Supported interactions

- **Applications**
  - [ ] Acknowledge Application Disclosures
  - [ ] Create Application
  - [ ] Create Application Asset
  - [ ] Create Application Attachment
  - [ ] Create Application Bot
  - [ ] Delete Application
  - [ ] Delete Application Asset
  - [ ] Get Application
  - [ ] Get Application Assets
  - [ ] Get Application Disclosures
  - [ ] Get Application Discoverability State
  - [ ] Get Application Embedded Activity Config
  - [ ] Get Application Proxy Config
  - [x] Get Applications
  - [ ] Get Applications with Assets
  - [ ] Get Current Application
  - [x] Get Detectable Applications
  - [ ] Get Embedded Activities
  - [ ] Get Guild Applications
  - [ ] Get Partial Application
  - [ ] Get Partial Applications
  - [ ] Get Rich Presence Application
  - [ ] Get User Application Role Connection
  - [ ] Modify Application
  - [ ] Modify Application Bot
  - [ ] Modify Application Embedded Activity Config
  - [ ] Modify Application Proxy Config
  - [ ] Modify Current Application
  - [ ] Modify User Application Role Connection
  - [ ] Report Unverified Application
  - [ ] Reset Application Bot Token
  - [ ] Reset Application Secret
  - [ ] Set Application Embeddability
  - [ ] Transfer Application
  - [ ] Upload Unverified Application Icon
  - [ ] List Application Testers
  - [ ] Add Application Tester
  - [ ] Accept Application Tester Invitation
  - [ ] Remove Application Tester
  - [ ] Request Application Gateway Intents
  - [ ] Query Application Test Mode
  - [ ] Launch Embedded Activity
  - [ ] Leave Embedded Activity Instance
  - [ ] List OAuth2 Application Assets
  - [ ] Create OAuth2 Application Asset
  - [ ] Delete OAuth2 Application Asset
  - [ ] Proxy Application Assets
  - [ ] Upload Application Asset
  - [ ] Update Application Asset
  - [ ] Get RPC Application
  - [x] List User Application Role Connections
  - [ ] List Application Managed Links
  - [ ] Create Application Managed Link
  - [ ] Get Application Managed Link
  - [ ] Update Application Managed Link
  - [ ] Delete Application Managed Link
  - [ ] Create Application Quick Link
  - [ ] Get Application Quick Link
  - [ ] Get Application Verification Eligibility _(deprecated)_
  - [ ] Verify Application
  - [ ] List Social SDK Releases
  - [ ] Get Social SDK Release
  - [ ] Enable Social SDK
  - [ ] List Application External Identity Provider Configurations
  - [ ] Create Application External Identity Provider Configuration
  - [ ] Remove Application External Identity Provider Configuration
  - [ ] Get Application Undeletable Reason
- **Audit log**
  - [x] Get Guild Audit Log
  - [ ] List Guild Audit Log Entries
- **Auto moderation**
  - [ ] Clear Mention Raid Incident
  - [x] Create Guild AutoMod Rule
  - [x] Delete Guild AutoMod Rule
  - [ ] Execute AutoMod Alert Action
  - [x] Get Guild AutoMod Rule
  - [x] Get Guild AutoMod Rules
  - [ ] Modify AutoMod Incident Actions
  - [x] Modify Guild AutoMod Rule
  - [ ] Report AutoMod Incident
  - [ ] Resolve AutoMod Incident
  - [x] Validate Guild AutoMod Rule
- **Channels**
  - [ ] Acknowledge Blocked User Warning
  - [ ] Acknowledge Safety Warnings
  - [x] Add Channel Recipient
  - [ ] Add Safety Warning
  - [x] Add Thread Member
  - [ ] Batch Reject Message Requests
  - [x] Create Channel Tag
  - [x] Create Guild Channel
  - [x] Create Private Channel
  - [x] Create Thread
  - [x] Create Thread from Message
  - [x] Delete Channel
  - [x] Delete Channel Permission
  - [x] Delete Channel Tag
  - [ ] Delete Read State
  - [ ] Delete Safety Warnings
  - [x] Follow Channel
  - [x] Get Active Threads
  - [ ] Get Call Eligibility
  - [x] Get Channel
  - [ ] Get Channel Post Data
  - [ ] Get DM Channel
  - [x] Get Guild Active Threads
  - [x] Get Guild Channels
  - [ ] Get Guild Top Read Channels
  - [x] Get Joined Private Archived Threads
  - [x] Get Private Archived Threads
  - [x] Get Private Channels
  - [x] Get Public Archived Threads
  - [ ] Get Supplemental Message Request Data
  - [ ] Get Thread Member
  - [x] Get Thread Members
  - [x] Join Thread
  - [x] Leave Thread
  - [ ] Modify Call
  - [x] Modify Channel
  - [x] Modify Channel Permissions
  - [x] Modify Channel Status
  - [x] Modify Channel Tag
  - [x] Modify Guild Channel Positions
  - [ ] Modify Thread Settings
  - [ ] Reject Message Request
  - [x] Remove Channel Recipient
  - [x] Remove Thread Member
  - [ ] Report Safety Warning False Positive
  - [ ] Ring Channel Recipients
  - [ ] Search Threads
  - [ ] Stop Ringing Channel Recipients
  - [x] Trigger Typing Indicator
  - [ ] Update Message Request
  - [ ] Create Group DM Shell
  - [ ] Get Channel Linked Accounts
  - [ ] Remove Lobby Link
- **Clan**
  - [ ] Create Clan
  - [ ] Disable Clan
  - [ ] Get Clan
  - [ ] Get Clan Settings
  - [ ] Modify Clan Settings
  - [ ] Set Clan Identity
- **Discovery**
  - [ ] Add Guild Discovery Subcategory
  - [ ] Get Discoverable Guilds
  - [x] Get Discovery Categories
  - [ ] Get Discovery Slug
  - [x] Get Guild Discovery Metadata
  - [x] Get Guild Discovery Requirements
  - [ ] Modify Guild Discovery Metadata
  - [ ] Remove Guild Discovery Subcategory
  - [ ] Search Discoverable Guilds
  - [ ] Search Published Guilds
  - [x] Validate Discovery Search Term
  - [ ] Get Guild Profile
  - [ ] Modify Guild Profile
- **Emoji**
  - [ ] Create Application Emoji
  - [x] Create Guild Emoji
  - [ ] Delete Application Emoji
  - [x] Delete Guild Emoji
  - [ ] Get Application Emoji
  - [ ] Get Application Emojis
  - [x] Get Emoji Guild
  - [ ] Get Emoji Source
  - [x] Get Guild Emoji
  - [x] Get Guild Emojis
  - [x] Get Guild Top Emojis
  - [ ] Modify Application Emoji
  - [x] Modify Guild Emoji
- **Family center**
  - [ ] Create Linked User Request
  - [x] Get Family Center Overview
  - [ ] Get Link Code
  - [x] Get Linked Users
  - [ ] Modify Linked User
  - [ ] Remove Linked User
- **Guild scheduled events**
  - [x] Create Guild Scheduled Event
  - [ ] Create Guild Scheduled Event Exception
  - [ ] Create Guild Scheduled Event Exception User
  - [x] Create Guild Scheduled Event User
  - [x] Delete Guild Scheduled Event
  - [ ] Delete Guild Scheduled Event Exception
  - [ ] Delete Guild Scheduled Event Exception User
  - [x] Delete Guild Scheduled Event User
  - [x] Get Guild Scheduled Event
  - [ ] Get Guild Scheduled Event Exception Users
  - [x] Get Guild Scheduled Event User Count
  - [x] Get Guild Scheduled Event Users
  - [x] Get Guild Scheduled Events
  - [x] Get User Guild Scheduled Events
  - [x] Modify Guild Scheduled Event
  - [ ] Modify Guild Scheduled Event Exception
- **Guild template**
  - [x] Create Guild Template
  - [x] Delete Guild Template
  - [x] Get Guild Template
  - [x] Get Guild Templates
  - [x] Modify Guild Template
  - [x] Sync Guild Template
  - [x] Use Guild Template
- **Guild**
  - [ ] Acknowledge DM Settings Upsell Modal
  - [ ] Action Guild Join Request
  - [ ] Action Guild Join Request by User
  - [ ] Add Guild Member
  - [x] Add Guild Member Role
  - [x] Add Guild Role Members
  - [ ] Bulk Action Guild Join Requests
  - [x] Bulk Guild Ban
  - [x] Create Guild
  - [x] Create Guild Ban
  - [ ] Create Guild Join Request
  - [ ] Create Guild Join Request Interview
  - [x] Create Guild Role
  - [x] Delete Guild
  - [x] Delete Guild Ban
  - [ ] Delete Guild Join Request
  - [x] Delete Guild Role
  - [ ] Get Admin Community Eligibility
  - [x] Get Guild
  - [x] Get Guild Ban
  - [x] Get Guild Bans
  - [x] Get Guild Basic
  - [ ] Get Guild Join Request
  - [ ] Get Guild Join Request Cooldown
  - [ ] Get Guild Join Requests
  - [x] Get Guild Member
  - [x] Get Guild Member Verification
  - [ ] Get Guild Members
  - [ ] Get Guild Members Supplemental
  - [x] Get Guild Onboarding
  - [x] Get Guild Preview
  - [x] Get Guild Prune
  - [x] Get Guild Role
  - [x] Get Guild Role Member Counts
  - [x] Get Guild Role Members
  - [x] Get Guild Roles
  - [x] Get Guild Vanity Invite
  - [x] Get Guild Welcome Screen
  - [x] Get Guild Widget
  - [ ] Get Guild Widget Image
  - [x] Get Guild Widget Settings
  - [x] Get Join Request Guilds
  - [x] Get User Guilds
  - [ ] Join Admin Community
  - [ ] Join Guild
  - [ ] Join Wumpus Feedback Squad
  - [x] Leave Guild
  - [x] Modify Current Guild Member
  - [x] Modify Current Guild Member Nick
  - [x] Modify Guild
  - [x] Modify Guild Member
  - [ ] Modify Guild Member Profile
  - [ ] Modify Guild Member Verification
  - [ ] Modify Guild MFA Level
  - [ ] Modify Guild Onboarding
  - [x] Modify Guild Role
  - [x] Modify Guild Role Positions
  - [ ] Modify Guild Vanity Invite
  - [x] Modify Guild Welcome Screen
  - [x] Modify Guild Widget
  - [x] Prune Guild
  - [ ] Query Guild Members
  - [x] Remove Guild Member
  - [x] Remove Guild Member Role
  - [ ] Reset Guild Join Request
  - [x] Search Guild Bans
  - [ ] Search Guild Members
  - [ ] Get Guild Ownership Transfer Code
  - [ ] List Guild Members With Unusual DM Activity
  - [x] Get Current Guild Member
  - [ ] List Guild Role Connections Configurations
  - [ ] Get Guild Role Connection Configuration
  - [ ] Modify Guild Role Connection Configuration
  - [ ] Get Guild Role Connection Eligibility
  - [ ] Assign Guild Role Connection
  - [ ] Unassign Guild Role Connection
  - [ ] Get Current User Guild Join Request
  - [ ] Acknowledge Guild Join Request
  - [ ] Action Guild Join Request by ID _(deprecated)_
  - [ ] List User Guild Join Requests
  - [ ] List Guild Onboarding Allowed Applications
  - [ ] Create Guild Onboarding Responses
  - [ ] Modify Guild Onboarding Responses
  - [x] Get Guild New Member Welcome
  - [ ] Modify Guild New Member Welcome
  - [ ] Modify Guild New Member Action
  - [ ] Modify Guild Resource Channel
  - [ ] Get Guild New Member Actions
  - [ ] Complete Guild New Member Action
  - [ ] List Guild Top Games
  - [ ] List Premium Guild Subscriptions
  - [ ] Create Premium Guild Subscriptions
  - [ ] Delete Premium Guild Subscription
  - [ ] List Guild Powerups
  - [ ] Add Guild Powerup
  - [ ] Modify Guild Powerup
  - [ ] Remove Guild Powerup
  - [ ] List Guild Game Servers
  - [ ] List Guild Game Server Regions
  - [ ] Wake Guild Game Server
  - [ ] Migrate Pin Permission
  - [ ] Migrate Bypass Slowmode Permission
  - [ ] Query Student Hubs
  - [ ] Join Student Hub
  - [ ] Join Student Hub Waitlist
  - [ ] Get Guild Role Subscriptions Settings
  - [ ] Modify Guild Role Subscriptions Settings
  - [ ] Create Guild Role Subscription Group Listing
  - [ ] Get Guild Role Subscription Group Listing
  - [ ] List Guild Role Subscription Group Listings
  - [ ] Modify Guild Role Subscription Group Listing
  - [ ] Delete Guild Role Subscription Group Listing
  - [ ] Create Guild Role Subscription Listing
  - [ ] Modify Guild Role Subscription Listing
  - [ ] Delete Guild Role Subscription Listing
  - [ ] Archive Guild Role Subscription Listing
  - [ ] List Guild Role Subscription Trials
  - [ ] Modify Guild Role Subscription Listing Trial
  - [ ] List Guild Role Subscription Listing Templates
  - [ ] Get Guild Role Subscription Listing Trial Eligibility
  - [ ] Get Creator Monetization Eligibility
  - [ ] Create Creator Monetization Enable Request
  - [ ] Accept Creator Monetization Enable Request Terms _(deprecated)_
  - [ ] Accept Creator Monetization Terms
  - [ ] Get Creator Monetization Restrictions
  - [ ] Get Creator Monetization Marketing Onboarding
  - [ ] Update Creator Monetization Team
  - [ ] Accept Creator Monetization New Terms Demonetized
  - [ ] Remove Creator Monetization
  - [ ] Create Guild Product Listing
  - [ ] List Guild Product Listings
  - [ ] Get Guild Product Listing
  - [ ] Modify Guild Product Listing
  - [ ] Delete Guild Product Listing
  - [ ] Get Guild Product Listing Attachment URL
- **Integration**
  - [ ] Delete Channel Integration
  - [ ] Delete Guild Integration
  - [ ] Enable Guild Integration
  - [ ] Get Channel Integrations
  - [x] Get Guild Integration Application IDs
  - [x] Get Guild Integrations
  - [ ] Get Suggested GIF Search Terms
  - [ ] Get Trending GIF Categories
  - [ ] Get Trending GIF Search Terms
  - [x] Get Trending GIFs
  - [ ] Join Integration Guild
  - [ ] Migrate Guild Command Scope
  - [ ] Modify Guild Integration
  - [x] Search GIFs
  - [ ] Search Tenor GIFs
  - [ ] Sync Guild Integration
  - [ ] Track Selected GIF
  - [ ] Create Guild Integration
- **Invite**
  - [ ] Accept Invite
  - [x] Create Channel Invite
  - [ ] Create User Invite
  - [x] Delete Invite
  - [x] Get Channel Invites
  - [x] Get Guild Invites
  - [x] Get Invite
  - [ ] Get User Invites
  - [ ] Revoke User Invites
  - [ ] List Invite Friend Members
  - [ ] List Invite Target Users
  - [ ] Update Invite Target Users
  - [ ] Get Invite Target Users Job Status
- **Message**
  - [x] Acknowledge Message
  - [ ] Acknowledge Pinned Messages
  - [ ] Create Attachments
  - [x] Create DM Message
  - [ ] Create Greet Message
  - [x] Create Message
  - [x] Create Poll Vote
  - [x] Create Reaction
  - [x] Crosspost Message
  - [x] Delete All Reactions
  - [ ] Delete Attachment
  - [ ] Delete Conversation Summary
  - [x] Delete DM Message
  - [x] Delete Message
  - [x] Delete Own Reaction
  - [x] Delete Reaction
  - [x] Delete Reaction Emoji
  - [x] Edit DM Message
  - [x] Edit Message
  - [x] End Poll
  - [x] Get Answer Voters
  - [ ] Get Channel Media Preview
  - [ ] Get Conversation Summaries
  - [x] Get Message
  - [x] Get Messages
  - [x] Get Pinned Messages
  - [x] Get Reactions
  - [ ] Hide Message from Guild Feed
  - [x] Pin Message
  - [ ] Preload Messages
  - [ ] Refresh Attachment URLs
  - [x] Search Messages
  - [ ] Unfurl Embed
  - [ ] Unfurl Embeds
  - [x] Unpin Message
  - [ ] List DM Messages
  - [ ] Search Guild Messages
  - [ ] Search Channel Messages
  - [ ] Search Guild Messages by Tab
  - [ ] Search Channel Messages by Tab
  - [ ] Search User Messages by Tab
  - [ ] Scan Explicit Media
  - [ ] Bulk Scan Explicit Media
  - [ ] Report Sent Explicit Content False Positive
  - [ ] Report Explicit Content False Positive
  - [ ] Unhide Message from Guild Feed
  - [ ] Get Message Interaction Data
  - [ ] List Message Pins
  - [x] List Poll Answer Voters
  - [ ] List User Message Summaries
- **Premium referrals**
  - [ ] Create Premium Referral
  - [ ] Get Premium Referral
  - [ ] Get Premium Referral Eligibility
  - [ ] Get Premium Referral Eligible Users
  - [ ] Preview Premium Referral
  - [x] Get Premium Referral Incentive Eligibility
- **Presence**
  - [ ] Create Headless Session
  - [ ] Delete Headless Session
  - [ ] Get Activity Metadata
  - [ ] Get Activity Secret
  - [ ] Get Presences
  - [ ] Update Presence
  - [ ] List Presences for Xbox
  - [ ] List Global Activity Statistics
  - [ ] List Application Activity Statistics
  - [x] List User Application Activity Statistics
  - [ ] Update Activity Session
  - [ ] Update Activity Subscriptions
- **Quest**
  - [ ] Accept Quest
  - [ ] Claim Quest Reward
  - [ ] Complete Quest
  - [ ] Dismiss Quest Content
  - [ ] Get Available Quests
  - [ ] Get Quest Reward Code
  - [ ] Reset Quest
  - [ ] Reset Quest Dismissibility
  - [ ] Send Quest Heartbeat
  - [x] List Current User Quests
  - [x] List Claimed Quests
  - [ ] Get Quest Config
  - [ ] Get Quest Preview
  - [ ] Get Quest Placement
  - [ ] Get Earned Quest Placement
  - [ ] Get Quest Decisions
  - [ ] Get Quest Creative Preview
  - [ ] Claim Quest Creative Reward
  - [ ] Send Quest Video Progress
  - [ ] Start Console Quest
  - [ ] Stop Console Quest
  - [ ] Reset Recent Quest Completions
- **Relationship**
  - [ ] Bulk Remove Relationships
  - [ ] Create Game Relationship
  - [ ] Create Game Relationship by Application
  - [ ] Create Relationship
  - [x] Get Friend Suggestions
  - [x] Get Game Relationships
  - [x] Get Relationships
  - [x] Ignore User
  - [ ] Modify Relationship
  - [ ] Remove Friend Suggestion
  - [ ] Remove Game Relationship
  - [ ] Remove Game Relationship by Application
  - [x] Remove Relationship
  - [ ] Send Friend Request
  - [ ] Send Game Friend Request
  - [x] Unignore User
  - [ ] Bulk Add Relationships
- **Soundboard**
  - [ ] Create Guild Soundboard Sound
  - [x] Delete Guild Soundboard Sound
  - [x] Get Default Soundboard Sounds
  - [x] Get Guild Soundboard Sound
  - [x] Get Guild Soundboard Sounds
  - [x] Get Soundboard Sound Guild
  - [x] Modify Guild Soundboard Sound
  - [x] Send Soundboard Sound
- **Stage instance**
  - [x] Delete Stage Instance
  - [x] Get Stage Instance
  - [x] Modify Stage Instance
  - [x] Create Stage Instance
- **Sticker**
  - [ ] Create Guild Sticker
  - [x] Delete Guild Sticker
  - [x] Get Guild Sticker
  - [x] Get Guild Stickers
  - [x] Get Sticker
  - [x] Get Sticker Guild
  - [x] Get Sticker Pack
  - [x] Get Sticker Packs
  - [x] Modify Guild Sticker
- **Team**
  - [ ] Accept Team Invite
  - [ ] Add Team Member
  - [ ] Create Company
  - [ ] Create Team
  - [ ] Delete Team
  - [ ] Get Team
  - [ ] Get Team Applications
  - [ ] Get Team Members
  - [ ] Get Team Payout Onboarding
  - [ ] Get Team Payout Report
  - [ ] Get Team Payouts
  - [ ] Get Team Stripe Connect URL
  - [ ] Get Teams
  - [ ] Modify Team
  - [ ] Modify Team Member
  - [ ] Remove Team Member
  - [ ] Search Companies
  - [ ] Get Company
  - [ ] Create Team Identity Verification
  - [ ] Get Team Identity Verification
- **User settings**
  - [x] Change username
  - [x] Change global name
  - [ ] Request mail change
  - [x] Change email
  - [x] Change password
  - [x] Change avatar
  - [x] Change banner
  - [x] Change bio
  - [x] Change pronouns
  - [x] Change accent color
  - [x] Change date of birth
  - [ ] Change flags
  - [ ] Change avatar decoration
  - [ ] Bulk Modify User Guild Settings
  - [ ] Create Notification Settings Snapshot
  - [ ] Delete Notification Settings Snapshot
  - [x] Get Email Settings
  - [ ] Get Notification Settings Snapshots
  - [x] Get User Consents
  - [x] Get User Settings
  - [x] Get User Settings Proto
  - [ ] Modify Notification Settings
  - [ ] Modify User Consents
  - [ ] Modify User Guild Settings
  - [ ] Modify User Settings
  - [ ] Modify User Settings Proto
  - [ ] Restore Notification Settings Snapshot
  - [ ] Modify Email Settings
  - [ ] Modify Audio Settings
  - [ ] List Video Filter Assets
  - [ ] Create Video Filter Asset
  - [ ] Delete Video Filter Asset
  - [ ] Mark Video Filter Asset Last Used
- **User**
  - [ ] Apply Confetti Potion
  - [ ] Authorize User Connection
  - [ ] Confirm Tutorial Indicator
  - [ ] Create Contact Sync Connection
  - [ ] Create Domain Connection
  - [ ] Create Pomelo Migration
  - [ ] Create User Connection Callback
  - [ ] Create User Harvest
  - [ ] Create WebAuthn Authenticator
  - [x] Delete Recent Mention
  - [ ] Delete User
  - [ ] Delete User Connection
  - [ ] Delete WebAuthn Authenticator
  - [ ] Disable SMS MFA
  - [ ] Disable TOTP MFA
  - [ ] Disable User
  - [ ] Enable SMS MFA
  - [ ] Enable TOTP MFA
  - [ ] Get Backup Codes
  - [x] Get Channel Affinities
  - [ ] Get Confetti Potions
  - [x] Get Current User
  - [ ] Get Friend Token
  - [x] Get Guild Affinities
  - [x] Get Mutual Relationships
  - [ ] Get Pomelo Eligibility
  - [x] Get Pomelo Suggestions
  - [x] Get Recent Mentions
  - [ ] Get User
  - [x] Get User Affinities
  - [ ] Get User Affinities v2
  - [ ] Get User Connection Access Token
  - [ ] Get User Connection Subreddits
  - [x] Get User Connections
  - [x] Get User Harvest
  - [x] Get User Note
  - [x] Get User Notes
  - [x] Get User Premium Usage
  - [x] Get User Profile
  - [ ] Get User Profile Effects
  - [ ] Get WebAuthn Authenticators
  - [ ] Join Active Developer Program
  - [ ] Join HypeSquad Online
  - [ ] Leave Active Developer Program
  - [ ] Leave HypeSquad Online
  - [ ] Modify Current User
  - [ ] Modify Current User Account
  - [ ] Modify User Connection
  - [ ] Modify User Email
  - [x] Modify User Note
  - [ ] Modify User Profile
  - [ ] Modify WebAuthn Authenticator
  - [ ] Refresh User Connection
  - [ ] Send Backup Codes Challenge
  - [ ] Suppress Tutorial
  - [ ] Verify User Captcha
  - [ ] Verify User Email Change
  - [ ] Report Meaningfully Online
  - [x] List Recent Avatars
  - [ ] Delete Recent Avatar
  - [ ] Disable User Account
  - [ ] Delete User Account
  - [ ] Modify User Agreements
  - [ ] Get Unique Username Suggestions _(deprecated)_
  - [ ] Get Unique Username Eligibility
  - [ ] Create Unique Username _(deprecated)_
  - [ ] Set Guild Identity
  - [x] Get User Survey
  - [ ] Acknowledge User Survey
  - [x] Get Tutorial
  - [ ] Submit Developer Portal CSAT Survey
  - [x] List Saved Messages
  - [ ] Save Message
  - [ ] Unsave Message
  - [ ] Verify Age
  - [ ] Create User Identity Verification _(deprecated)_
  - [ ] Get User Identity Verification _(deprecated)_
- **Voice**
  - [ ] Broadcast Stream Notification
  - [x] Get Current User Voice State
  - [x] Get Guild Voice Regions
  - [ ] Get Stream Preview
  - [x] Get User Voice State
  - [ ] Get Voice Filters Catalog
  - [x] Get Voice Regions
  - [x] Modify Current User Voice State
  - [x] Modify User Voice State
  - [ ] Send Voice Channel Effect
  - [ ] Upload Stream Preview
  - [ ] Upload Voice Public Key
  - [ ] Verify Voice Public Key
  - [ ] Send Custom Call Sound
  - [ ] Modify Stream
  - [ ] Upload Video Stream Preview
- **Webhook**
  - [x] Create Webhook
  - [x] Delete Webhook
  - [ ] Delete Webhook Message
  - [ ] Delete Webhook with Token
  - [ ] Edit Webhook Message
  - [ ] Execute GitHub-Compatible Webhook
  - [ ] Execute Slack-Compatible Webhook
  - [ ] Execute Webhook
  - [x] Get Channel Webhooks
  - [x] Get Guild Webhooks
  - [x] Get Webhook
  - [ ] Get Webhook Message
  - [ ] Get Webhook with Token
  - [x] Modify Webhook
  - [ ] Modify Webhook with Token
  - [ ] Get Service Webhook
  - [ ] Execute Service Webhook
- **Application Directory**
  - [ ] List Application Directory Categories
  - [ ] List Application Directory Collections
  - [ ] Get Application Directory Application
  - [ ] Get Application Directory Application Embed
  - [ ] List Application Directory Similar Applications
  - [ ] Search Applications Directory
- **Billing**
  - [x] Get Billing Country Code
  - [x] Get Billing Location Info
  - [x] List Payment Sources
  - [ ] Get Payment Source
  - [ ] Get Payment Source Creation Context
  - [ ] Create Payment Source
  - [ ] Modify Payment Source
  - [ ] Delete Payment Source
  - [ ] Validate Billing Address
  - [ ] Get Stripe Setup Intent Secret
  - [ ] Create PayPal Billing Agreement Token
  - [ ] List Available Adyen Payment Methods
  - [ ] Create Billing Popup Bridge
  - [ ] Create Billing Popup Bridge Redirect
  - [ ] Create Billing Popup Bridge Callback
  - [x] Get Localized Pricing Promo
  - [ ] Get User Offer
  - [ ] Acknowledge User Offer
  - [ ] Create Churn User Offer
  - [ ] Get Churn User Offer
  - [x] Get User Trial Offer _(deprecated)_
  - [ ] Acknowledge User Trial Offer _(deprecated)_
  - [ ] Redeem User Offer
  - [x] Get Checkout Recovery
  - [x] List Premium User Affinities
  - [ ] List Eligible Application Subscription Guilds
- **Collectibles**
  - [x] List Collectibles Categories _(deprecated)_
  - [x] List Collectibles Categories V2
  - [x] Get Collectibles Shop
  - [ ] Search Collectibles
  - [ ] Get Collectibles Product
  - [x] List User Purchased Collectibles
  - [ ] Get Valid Collectibles Gift Recipient
  - [ ] Get Valid Collectibles Gift Recipients Batch
  - [ ] Claim Premium Collectibles Product
  - [ ] Claim Reward Category Product
  - [ ] Get Collectibles Marketing
  - [ ] Get Collectibles Shop Tab Layout
- **Connected Accounts**
  - [ ] Authorize User Connection
  - [ ] Create User Connection Callback
  - [ ] Create Contact Sync Connection
  - [ ] Update External Friend List Entries
  - [ ] Contact Sync Settings
  - [ ] Create Domain Connection
  - [x] List User Connections
  - [ ] Get User Connection Access Token
  - [ ] List User Connection Subreddits
  - [ ] Refresh User Connection
  - [ ] Modify User Connection
  - [ ] Delete User Connection
  - [ ] List User Linked Connections
  - [ ] Create Console Connection
  - [ ] Cancel Console Connection Request
  - [ ] List Console Devices
  - [ ] Send Console Command
  - [ ] Cancel Console Command
- **Directory Entry**
  - [ ] Get Directory Counts
  - [ ] List Directory Entries
  - [ ] List Partial Directory Entries
  - [ ] Search Directory Entries
  - [ ] Get Directory Entry
  - [ ] Create Directory Entry
  - [ ] Modify Directory Entry
  - [ ] Delete Directory Entry
  - [ ] Get Directory Broadcast Info
- **Entitlements**
  - [x] List User Entitlements
  - [x] List User Giftable Entitlements
  - [ ] List Guild Entitlements
  - [ ] List Application Entitlements
  - [ ] List User Application Entitlements
  - [ ] Get Application Entitlement
  - [ ] Consume Application Entitlement
  - [ ] Delete Application Entitlement
  - [x] Get Gift Code
  - [ ] Redeem Gift Code
  - [ ] List User Gift Codes
  - [ ] Create User Gift Code
  - [ ] Revoke User Gift Code
  - [ ] List Application Gift Code Batches
  - [ ] Create Application Gift Code Batch
  - [ ] Get Application Gift Code Batch
- **Game Invites**
  - [ ] Create Game Invite
  - [ ] Delete Game Invite
  - [ ] Delete Game Invites
- **Game**
  - [ ] List Application Game Claims
  - [ ] Get Application Game Claim
  - [ ] Create Application Game Claim
  - [ ] Modify Application Game Claim
  - [ ] Delete Application Game Claim
  - [ ] List Detectable Non Game Applications
  - [ ] List Detectable Games
  - [ ] List Detectable Game Exclusions
  - [ ] List Games
  - [ ] Get Game
  - [ ] List Game Announcements
- **Guild Analytics**
  - [ ] List Guild Growth Activation Overview
  - [ ] List Guild Growth Activation Joins
  - [ ] List Guild Growth Activation Joins by Invite
  - [ ] List Guild Growth Activation Joins by Referrer
  - [ ] List Guild Growth Activation Joins by Sources
  - [ ] List Guild Growth Activation Leavers
  - [ ] List Guild Growth Activation Percentages
  - [ ] List Guild Growth Activation Retention
  - [ ] List Guild Growth Activation Membership
  - [ ] List Guild Engagement Base
  - [ ] List Guild Engagement Overview
  - [ ] List Guild Engagement Muters
  - [ ] List Guild Engagement Pruneable Members
  - [ ] List Guild Engagement Text Channels
  - [ ] List Guild Engagement Voice Channels
  - [ ] List Guild Audience New Members by Discord Tenure
  - [ ] List Guild Audience Participators by Guild Tenure
  - [ ] List Guild Audience Participators by Platform
  - [ ] List Guild Audience Participators by Registration Country
  - [ ] List Guild Channel Following Overview
  - [ ] List Guild Channel Following by Channel
  - [ ] List Guild Channel Following Reach
  - [ ] List Guild Channel Following Guild Size _(deprecated)_
  - [ ] List Guild Channel Following Guild Size by Channel
  - [ ] List Guild Welcome Screen Funnel
  - [ ] List Guild Welcome Screen Users _(deprecated)_
- **Lobby**
  - [ ] Leave Lobby
  - [ ] Create Lobby Invite for Current User
  - [ ] Create Lobby Invite
  - [ ] Modify Lobby Linked Channel
  - [ ] List Lobby Messages
  - [ ] Create Lobby Message
- **Notification Center**
  - [x] List Notification Center Items
  - [ ] Delete Notification Center Item
  - [ ] Acknowledge Notification Center Item
  - [ ] Bulk Acknowledge Notification Center Items
- **Payment**
  - [ ] Verify Purchase Request
  - [ ] Resend Payment Verification Email
  - [x] List Payments
  - [ ] Get Payment
  - [ ] Void Payment
  - [ ] Get Payment Invoice Breakdown
- **Promotion**
  - [x] List Outbound Promotions _(deprecated)_
  - [x] List Promotions
  - [x] List BOGO Promotions
  - [x] List Claimed Promotions
  - [ ] Claim Promotion
- **Safety Hub**
  - [x] Get User Safety Hub
  - [ ] Get Suspended User Safety Hub
  - [ ] Request Classification Review
  - [ ] Request Classification Review for Suspended User
  - [ ] Check Age Verification for Suspended User
  - [ ] Request Age Verification for Suspended User
- **Store**
  - [ ] List Application SKUs
  - [ ] Create SKU
  - [ ] Get SKU
  - [ ] Modify SKU
  - [ ] List SKU Store Listings
  - [ ] Create Store Listing
  - [ ] Get Store Listing
  - [ ] Modify Store Listing
  - [ ] Delete Store Listing
  - [ ] List Application Published Store Listings
  - [ ] Get Application Primary Store Listing
  - [ ] List Bulk Application Primary Store Listing
  - [ ] Get SKU Published Store Listing
  - [ ] List Subscription Plans
  - [ ] List Published Subscription Plans
  - [ ] List Bulk Published Subscription Plans
  - [ ] Get Subscription Group Listing By Subscription Plan
  - [ ] Get SKU Purchase Preview
  - [ ] Create SKU Purchase
  - [ ] List Application Store Assets
  - [ ] Create Application Store Asset
  - [ ] Delete Application Store Asset
  - [x] List Store Price Tiers
  - [ ] Get Store Price Tier
  - [ ] Get EULA
  - [ ] Get Application Store Layout
  - [ ] Modify Application Storefront Publish States
  - [ ] Get Consumable SKU Pricing
  - [ ] Get HD Streaming Consumable
  - [ ] Apply HD Streaming Consumable
  - [ ] Get Confetti Consumable
  - [ ] Apply Confetti Consumable
  - [x] Get Virtual Currency Balance
  - [ ] Redeem Virtual Currency
  - [ ] Get Application Storefront for Premium Button
  - [ ] Get Storefront Collection
  - [ ] Get Storefront Product
  - [ ] Get Storefront Product By SKU ID
  - [ ] List Storefront Products By SKU ID
  - [ ] List Storefront SKU Prices
  - [ ] Get Guild Application Storefront
  - [ ] List Social Layer SKUs
  - [ ] Create Social Layer SKU
  - [ ] Get Application Storefront
  - [ ] Modify Application Storefront
  - [ ] Delete Application Storefront
  - [ ] Get Guild Application SKU Storefront _(deprecated)_
  - [ ] Get Application SKU Storefront
  - [ ] Get Guild Application Storefront Announcement
  - [ ] Check Social Layer SKU Purchase Eligibility By Guild _(deprecated)_
  - [ ] Check Social Layer SKU Purchase Eligibility
  - [ ] Get Social Layer Storefront Config
  - [ ] Get Social Layer Storefront Eligibilities
- **Subscription**
  - [x] List Subscriptions
  - [ ] Get Subscription
  - [ ] Create Subscription
  - [ ] Modify Subscription
  - [ ] Delete Subscription
  - [ ] Create Subscription Preview
  - [ ] Get Subscription Preview
  - [ ] Modify Subscription Preview
  - [ ] List Subscription Invoices
  - [ ] Pay Subscription Invoice
  - [ ] Claim Subscription Promotion Reward
  - [ ] Get Premium Guild Subscription Cooldown
  - [x] List Applied Premium Guild Subscriptions
  - [x] List Premium Guild Subscription Slots
  - [ ] Cancel Premium Guild Subscription Slot
  - [ ] Uncancel Premium Guild Subscription Slot
- **Checkpoint**
  - [ ] Get Checkpoint
  - [ ] Claim Checkpoint Avatar Decoration
- **Application Commands**
  - [ ] Get Application Command Index
  - [ ] Get Channel Application Command Index
  - [ ] Get Guild Application Command Index
  - [ ] Get User Application Command Index
  - [ ] List Global Application Commands
  - [ ] Create Global Application Command
  - [ ] Get Global Application Command
  - [ ] Modify Global Application Command
  - [ ] Delete Global Application Command
  - [ ] List Guild Application Commands
  - [ ] Create Guild Application Command
  - [ ] Get Guild Application Command
  - [ ] Modify Guild Application Command
  - [ ] Delete Guild Application Command
  - [ ] List Guild Application Command Permissions
  - [ ] Get Application Command Permissions
  - [ ] Modify Application Command Permissions
- **Interactions**
  - [ ] Create Interaction Response
  - [ ] Get Original Interaction Response
  - [ ] Modify Original Interaction Response
  - [ ] Delete Original Interaction Response
  - [ ] Create Followup Message
  - [ ] Get Followup Message
  - [ ] Modify Followup Message
  - [ ] Delete Followup Message
  - [ ] Create Interaction
