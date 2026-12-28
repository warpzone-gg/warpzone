/*
 * warpzone.h — the Warpzone client library for games.
 *
 * Online rooms, NAT traversal with relay fallback, encrypted peer channels,
 * ranked matchmaking, leaderboards, update checks and mod sync, for any game
 * written in C or C++. Link the static library for your platform
 * (libwarpzone.a / warpzone.lib) from the Warpzone release; no Rust toolchain
 * is needed. Guide: docs/integration.md. License: MIT.
 *
 * Threading: wz_* functions must be called from one thread (your game loop).
 * The library runs internal threads for HTTP and for keeping the room alive
 * while the game does not poll (see wz_set_hang_limit); it never calls back into
 * your code, except for the wz_replay_game callbacks, which run on your thread
 * inside the wz_replay_* and wz_spectator_* calls you make. Call wz_poll() once
 * per frame, then drain wz_next_event().
 *
 * Requests (host, join, queue, ...) return at once; their outcome arrives as
 * an event. Complex data travels as JSON strings in event.json, with the same
 * shapes as the HTTP API (docs/api.md).
 */
#ifndef WARPZONE_H
#define WARPZONE_H

#include <stddef.h>
#include <stdint.h>

#ifdef __cplusplus
extern "C" {
#endif

#define WZ_ABI_VERSION 1

/* Largest payload of one wz_send() datagram. */
#define WZ_MAX_DATAGRAM 1100

/* Peer channels 250-255 are reserved by Warpzone. */
#define WZ_RESERVED_CHANNELS 250

/* The channel the spectator stream arrives on: hand its data to wz_spectator_receive(). */
#define WZ_SPECTATOR_CHANNEL 254

typedef struct wz_client wz_client;
typedef struct wz_seats wz_seats;
typedef uint32_t wz_peer;

typedef enum wz_event_type {
    WZ_EVENT_NONE = 0,
    WZ_EVENT_LOGGED_IN = 1,       /* json {"account": {...} | null, "roles": [...]} */
    WZ_EVENT_REGISTERED = 2,      /* json account {"id","username","created"} */
    WZ_EVENT_ROOM_HOSTED = 3,     /* json {"room": RoomInfo, "code": str|null, "invite": str} */
    WZ_EVENT_ROOM_JOINED = 4,     /* json {"room": RoomInfo, "host": bool} */
    WZ_EVENT_KNOCKING = 5,        /* json {"room": RoomInfo} — waiting for the host */
    WZ_EVENT_KNOCK_DENIED = 6,    /* json {"room": id} */
    WZ_EVENT_KNOCK = 7,           /* host: json {"knock","account","username"} → wz_answer_knock() */
    WZ_EVENT_PEER_JOINED = 8,     /* peer; json {"account","username"} */
    WZ_EVENT_PEER_CONNECTED = 9,  /* peer; json {"relayed": bool} */
    WZ_EVENT_PEER_PATH = 10,      /* peer; json {"relayed": bool} */
    WZ_EVENT_PEER_DATA = 11,      /* peer, channel, reliable, data/len */
    WZ_EVENT_PEER_LEFT = 12,      /* peer; json {"account"} */
    WZ_EVENT_ROOM_CLOSED = 13,    /* json {"room"} */
    WZ_EVENT_KICKED = 14,         /* json {"room","banned"} */
    WZ_EVENT_ROOM_LIST = 15,      /* json [RoomInfo, ...] */
    WZ_EVENT_QUEUED = 16,         /* json QueueStatus */
    WZ_EVENT_MATCH_FOUND = 17,    /* json {"match_id","queue","room","host","teams"} — joined automatically */
    WZ_EVENT_MATCH_FINISHED = 18, /* json {"match_id","state"}: rated | disputed | abandoned */
    WZ_EVENT_MATCH_REPORTED = 19, /* json MatchInfo */
    WZ_EVENT_SCORE = 20,          /* json {"board", "result": {"best","rank","improved"}} */
    WZ_EVENT_STANDINGS = 21,      /* json StandingsResponse */
    WZ_EVENT_BOARD = 22,          /* json BoardResponse */
    WZ_EVENT_UPDATE = 23,         /* json UpdateInfo {"update_available","latest","changes":[...]} */
    WZ_EVENT_MODS_PROGRESS = 24,  /* json {"done","total"} bytes */
    WZ_EVENT_MODS_SYNCED = 25,    /* json {"lockfile": Lockfile, "paths": [str, ...]} in load order */
    WZ_EVENT_ERROR = 26,          /* json {"op","code","message"} */
    WZ_EVENT_SPECTATOR_JOINED = 27,    /* host: peer; json {"account","username"}. Not a player: add it to your wz_spectator_feed */
    WZ_EVENT_SPECTATOR_CONNECTED = 28, /* host: peer; json {"relayed": bool} */
    WZ_EVENT_SPECTATOR_LEFT = 29,      /* host: peer; json {"account"} */
    WZ_EVENT_ROOM_UPDATED = 30,        /* host: json {"room": RoomInfo} after wz_set_spectators */
    WZ_EVENT_FRIEND_REQUEST = 31,      /* json {"id","username","server"} -> wz_friends_answer() */
    WZ_EVENT_FRIEND_ACCEPTED = 32,     /* json {"username","server"} */
    WZ_EVENT_FRIEND_PRESENCE = 33,     /* json {"username","server","online","game","away"} */
    WZ_EVENT_FRIENDS = 34,             /* json FriendList, after wz_request_friends() */
    WZ_EVENT_OTHER_RULES = 35          /* json {"rules","game_version"}: a join was refused because the
                                        * room plays a rules number this build does not list; an
                                        * error "conflict" follows. wz_release_for_rules finds a build. */
} wz_event_type;

typedef struct wz_event {
    wz_event_type type;
    wz_peer peer;          /* PEER_* events */
    uint8_t channel;       /* PEER_DATA */
    uint8_t reliable;      /* PEER_DATA: 1 if sent reliably */
    const uint8_t *data;   /* PEER_DATA payload */
    size_t len;
    /* NUL-terminated JSON (or "{}"). data and json stay valid until the next
     * wz_next_event(), wz_poll() or wz_destroy() on this client. */
    const char *json;
} wz_event;

typedef struct wz_config {
    uint32_t abi;               /* WZ_ABI_VERSION */
    const char *server;         /* NULL: WARPZONE_SERVER or the public instance */
    const char *game;           /* your descriptor id, e.g. "my-game"    */
    const char *game_version;   /* your version, e.g. "0.3.0" */
    const char *home;           /* NULL: the shared data directory (identity, mods) */
    int auto_join_matches;      /* 1: join match rooms automatically */
} wz_config;

/* Library version string ("0.1.0"). */
const char *wz_version(void);

/* Last error of a call on this thread that returned NULL / -1. */
const char *wz_last_error(void);

/* Create a client and log in with the shared identity. NULL on failure. */
wz_client *wz_create(const wz_config *config);

/* The same, signed in as one of the accounts on this machine (its "id" from
 * wz_accounts_list(); see "accounts on this machine" below). */
wz_client *wz_create_as(const wz_config *config, const char *account_id);

/* Leave/close the current room and free everything. Closes (as host) or leaves its room first and waits until the server has
 * it, up to 3 s, so a game may destroy and exit right away. */
void wz_destroy(wz_client *c);

/* Process network traffic and results. Call every frame. A pause (a large
 * match loading on the game's thread) does no harm: the library keeps the
 * room alive by itself and holds what arrives for the next wz_poll(). */
void wz_poll(wz_client *c);

/* How long the game may go without wz_poll() before the library takes it for
 * hung and stops keeping its room alive (peers then see it leave within 15 s).
 * Default 300 s; 0: only wz_poll() keeps the room alive. */
void wz_set_hang_limit(wz_client *c, uint32_t seconds);

/* 1 and fills *out if an event was pending, else 0. */
int wz_next_event(wz_client *c, wz_event *out);

/* ---- identity ---------------------------------------------------------- */

/* Copies the username into buf (NUL-terminated) and returns its length,
 * or 0 when this device has no username yet (WZ_EVENT_LOGGED_IN tells). */
size_t wz_username(wz_client *c, char *buf, size_t cap);

/* Claim a username: WZ_EVENT_REGISTERED or WZ_EVENT_ERROR. */
void wz_register(wz_client *c, const char *username);

/* ---- rooms ------------------------------------------------------------- */

/* Host. options_json (all optional):
 * {"max_players": 4, "visibility": "public"|"unlisted"|"friends",
 *  "entry": "open"|"code"|"approve",
 *  "audience": {"languages": ["en"], "skill": "beginners"|"mixed"|"experienced",
 *               "style": "casual"|"serious"|"learning"},
 *  "preset": "ffa", "metadata": {"map": "Arena 3"}, "lockfile": "<hash>",
 *  "spectators": "nobody"|"friends"|"everyone", "spectator_delay_s": 0, "max_spectators": 16}
 * "friends" rooms are listed for the host's friends only, who join without a code. */
void wz_host(wz_client *c, const char *options_json);

/* Join a room by id; code and/or invite secret may be NULL. A room on another Warpzone
 * server is "<server>/<room>" (rooms from wz_list_rooms are found by id alone; their
 * RoomInfo has "server"); the session moves there for the visit (docs/federation.md). */
void wz_join(wz_client *c, const char *room, const char *code, const char *secret);

/* Join by the 6-character code alone (also codes of rooms on other servers;
 * "CODE@server" asks that server directly). */
void wz_join_code(wz_client *c, const char *code);

/* Watch a room instead of playing in it, if its "spectators" setting allows it. Spectators
 * hold no seat and bring no local players. WZ_EVENT_ROOM_JOINED follows, then the stream on
 * WZ_SPECTATOR_CHANNEL (see "spectators" below). */
void wz_join_spectator(wz_client *c, const char *room, const char *code, const char *secret);
void wz_join_code_spectator(wz_client *c, const char *code);
int wz_is_spectating(wz_client *c);

/* Host: who may watch from now on ("nobody", "friends", "everyone"), how far behind (seconds;
 * ladder rooms stay at 120 or more) and how many (-1 keeps it). WZ_EVENT_ROOM_UPDATED follows. */
void wz_set_spectators(wz_client *c, const char *who, uint32_t delay_s, int max_spectators);

/* Host: let spectators talk to the game on these n channels (a two-way connection, e.g. a
 * tunnelled client in a spectator mode); their data arrives as WZ_EVENT_PEER_DATA, everything
 * else from them is still dropped and they stay out of wz_broadcast. Holds for every room
 * from now on; n = 0 turns it off (the default). wz_is_spectator tells watchers apart. */
void wz_accept_spectator_data(wz_client *c, const uint8_t *channels, size_t n);
int wz_is_spectator(wz_client *c, wz_peer peer);

/* Read --warpzone-join/--warpzone-host/--warpzone-code from argv (and the environment).
 * Returns 1 if it started joining a room (by id or code), 2 if the launcher asked for the
 * host screen (open it and call wz_host), 0 otherwise. */
int wz_handle_launch(wz_client *c, int argc, const char *const *argv);

/* Android: the launcher's `warpzone.identity` extra (hex). Call before wz_create so the
 * game plays as the player chosen in the launcher. Returns 1 if the key changed, 0 if it
 * was already this one, -1 on error. */
int wz_adopt_identity(const char *seed_hex);

/* Android: the launcher's `warpzone.players` extra (JSON, launcher 0.3.26+), used instead of
 * wz_adopt_identity when it is there: the launcher's current player becomes the primary
 * account, its other players further accounts, all with their names, so the game's account
 * list is the launcher's. Call before wz_create (and again in onNewIntent). Returns 1 if the
 * primary key changed, 0 if not, -1 on error (wz_last_error). */
int wz_adopt_players(const char *players_json);

void wz_answer_knock(wz_client *c, const char *knock, int accept);

/* Host: replace the metadata shown in browsers (JSON object of strings). */
void wz_set_metadata(wz_client *c, const char *json_object);

/* Host: 1 = no new joiners (game started), 0 = open again. */
void wz_set_closed(wz_client *c, int closed);

void wz_kick(wz_client *c, int64_t account, int ban);

/* Leave (guest) or close (host) the current room. */
void wz_leave(wz_client *c);

/* Public rooms of this game, and friends-only rooms of this account's friends once it has
 * a username: WZ_EVENT_ROOM_LIST. */
void wz_list_rooms(wz_client *c, int only_with_space);

/* The build's rules numbers, separated by commas: one per game or mode with rules of its own
 * ("s2,s3,w"; each 1-40 of A-Z a-z 0-9 . _ - +, at most 32; NULL: none). A room plays ONE
 * rules number, and a build plays in it when that number is in its list, whatever their
 * game_version: wz_join* send the list, a room with a number not in it refuses the join
 * (WZ_EVENT_OTHER_RULES, then WZ_EVENT_ERROR code "conflict"). wz_host and wz_queue use the
 * number picked with wz_select_rules, the first one until then; the ladder matches by it.
 * Rooms list it as RoomInfo "rules"; without rules on either side the exact game_version
 * decides, as before. Call it once after wz_create. */
void wz_set_rules(wz_client *c, const char *rules);

/* Pick which of the build's rules numbers it plays now (another game or mode was chosen).
 * The host of a room changes the room's number with it (WZ_EVENT_ROOM_UPDATED follows);
 * guests whose builds do not list it can no longer join. Ignored when not in wz_set_rules. */
void wz_select_rules(wz_client *c, const char *rules);

/* The newest release of game whose rules numbers include rules and whose files the server
 * still keeps: ReleaseEntry JSON {"version","published","prerelease","rules","pinned","kept",
 * "bytes"} ("rules": a string when it has one number, a list otherwise), or "null". Blocking; free with wz_string_free. server NULL = the default server. */
char *wz_release_for_rules(const char *game, const char *rules, const char *server);

int wz_is_host(wz_client *c);

/* ---- peers ------------------------------------------------------------- */

/* Send up to WZ_MAX_DATAGRAM bytes. reliable=0: unreliable datagram (dropped
 * if not connected); 1: reliable, ordered per peer. Returns 1 if queued. */
int wz_send(wz_client *c, wz_peer peer, uint8_t channel, const void *data, size_t len, int reliable);

/* Send to every player (never to spectators); returns how many accepted it. */
int wz_broadcast(wz_client *c, uint8_t channel, const void *data, size_t len, int reliable);

size_t wz_peer_name(wz_client *c, wz_peer peer, char *buf, size_t cap);
int64_t wz_peer_account(wz_client *c, wz_peer peer);   /* -1 if unknown */
int wz_peer_rtt_ms(wz_client *c, wz_peer peer);        /* -1 if unknown */
int wz_peer_relayed(wz_client *c, wz_peer peer);       /* 1 relay, 0 direct, -1 unknown */

/* ---- ladder & leaderboards --------------------------------------------- */

/* Enter a ranked queue (ruleset NULL = "stock", else a lockfile hash). */
void wz_queue(wz_client *c, const char *queue, const char *ruleset);
void wz_leave_queue(wz_client *c);

/* report_json: {"placements": [[winner accounts], [second], ...],
 *               "state_hash": "optional final-state hash"} */
void wz_report_match(wz_client *c, const char *match_id, const char *report_json);

/* value: milliseconds for "time" boards, points for "score" boards, a plain
 * number (>= 0, lower wins) for "count" boards. A per_key family's boards are
 * "<family>.<key>" (key 1-48 of a-z 0-9 _ - .), made on the first score; an
 * unknown board answers 404 (WZ_EVENT_ERROR). WZ_EVENT_BOARD carries "key" on
 * such a board and, logged in with a username, "me": the own best and rank. */
void wz_submit_score(wz_client *c, const char *board, int64_t value, const char *ruleset, const char *replay_hash);
void wz_request_standings(wz_client *c, const char *queue, const char *season);
void wz_request_board(wz_client *c, const char *board, const char *ruleset, const char *season);

/* ---- updates & mods ---------------------------------------------------- */

/* Is there a newer release, and what changed since game_version:
 * WZ_EVENT_UPDATE. Show "changes" on the first start of a new version. */
void wz_check_update(wz_client *c);

/* Install (if needed) and activate the mod set of a room's lockfile:
 * WZ_EVENT_MODS_PROGRESS..., then WZ_EVENT_MODS_SYNCED with the paths.
 * A room's lockfile: the host passes it as "lockfile" to wz_host (e.g. the
 * "lockfile"."hash" of wz_mods_active); joiners find it as "lockfile" in the
 * RoomInfo of WZ_EVENT_ROOM_LIST and WZ_EVENT_ROOM_JOINED. */
void wz_sync_mods(wz_client *c, const char *lockfile_hash);

/* ---- mods from inside a game (0.3.62, docs/mods.md#from-inside-a-game) -
 *
 * The mod archive without a client: a game's own map/scenario catalog lists,
 * installs and removes mods. All but wz_mods_active BLOCK on the network
 * (call them from a loading screen or a thread). Strings: JSON, freed with
 * wz_string_free; NULL + wz_last_error on failure. server NULL = the
 * default server. game_version: the running game's version (the resolver
 * picks mod versions for it). extract: 1 = unpack each mod into a directory
 * (descriptor [mods] install = "extract"), 0 = keep the .zip.
 * {"lockfile","paths"}: the active Lockfile (null without mods) and the
 * content paths to load, in load order — the same set
 * <home>/mods/<game>/active.lock.json holds. */
char *wz_mods_list(const char *game, const char *category, const char *query, const char *server); /* [ModSummary]; category/query NULL = all */
char *wz_mod_detail(const char *game, const char *name, const char *server);                      /* ModDetail */
/* Resolve the active set + name (dependencies included), download, verify,
 * unpack, activate: {"lockfile","paths"}. */
char *wz_mods_add(const char *game, const char *game_version, const char *name, int extract, const char *server);
/* The same without name: {"lockfile": null, "paths": []} once none is left.
 * Fails when another active mod depends on name. */
char *wz_mods_remove(const char *game, const char *game_version, const char *name, int extract, const char *server);
/* The installed active set, offline and verified: {"lockfile","paths"}. */
char *wz_mods_active(const char *game);

/* Publishing from inside a game (0.3.71): upload as the local identity
 * (signed in like wz_mods_add; needs a registered account). manifest_json:
 * the warpzone-mod.json text (docs/mods.md#the-manifest; category one of
 * the game's), archive_path: the .zip. The version goes to the moderation
 * queue: {"name","version","sha256","state": "pending"}. BLOCKS. */
char *wz_mod_upload(const char *game, const char *manifest_json, const char *archive_path, const char *server);
/* The account's own mods in game, every version with its "state"
 * (pending, approved, rejected + "reason", hidden): [ModDetail]. BLOCKS. */
char *wz_mods_mine(const char *game, const char *server);

/* ---- accounts on this machine (one per player and controller) ---------- */
/*
 * A machine holds any number of Warpzone accounts — one per seat in a local
 * game. "primary" is the device's original identity; others are created
 * here (offline too: the name is claimed once a server answers) or added
 * with a link code from another device. Guide: docs/integration.md,
 * "Accounts per seat".
 *
 * Strings these functions return are allocated by the library: free them
 * with wz_string_free(). NULL / -1 = failure, see wz_last_error(). JSON
 * shapes are those of warpzone_core::accounts (LocalAccount:
 * {"id","key","username","created","last_used","pending_name",
 *  "name_conflict","account_id","server","public_key","recovery_shown"}).
 * Calls marked BLOCKS talk to the server (server NULL = the default) and
 * may take seconds: make them from a loading screen or your own thread.
 * They work on the home directory of wz_config.home / WARPZONE_HOME.
 */
void wz_string_free(char *s);

char *wz_accounts_list(void);                        /* JSON [LocalAccount]: primary first, then in creation order */
int wz_accounts_count(void);                         /* -1 on error */
char *wz_accounts_get(int index);                    /* JSON LocalAccount, index into wz_accounts_list() */
char *wz_accounts_create(const char *name);          /* new account, works offline; JSON LocalAccount */
char *wz_accounts_rename(const char *id, const char *name); /* before the name is claimed (pending or taken) */
/* BLOCKS. Claim the pending name: JSON {"outcome": "registered"|"existing"|
 * "name_taken"|"name_rejected"|"offline"|"no_name", "account"?, "message"?}.
 * name_taken/name_rejected set "name_conflict": ask the player for another. */
char *wz_accounts_register(const char *id, const char *server);
char *wz_accounts_reconcile(const char *server);     /* BLOCKS. Every account at once: JSON [{"id", "outcome", ...}] */
char *wz_accounts_link(const char *code, const char *server); /* BLOCKS. Add the account of a link code here: JSON LocalAccount */
char *wz_accounts_link_code(const char *id, const char *server); /* BLOCKS. JSON {"code","expires_in"} */
char *wz_accounts_recovery_code(const char *id);     /* the code itself (whoever has it IS this player) */
/* What removing would lose: JSON {"primary","registered","only_key","recovery_shown",
 * "unsynced","warning": text|null}. server NULL: do not ask the server. */
char *wz_accounts_remove_check(const char *id, const char *server);
int wz_accounts_remove(const char *id);              /* from this machine only; not "primary" */
int wz_accounts_touch(const char *id);               /* mark as just used (pickers sort by last_used) */
/* Per-account player settings of a game (colour, race, controls): JSON or
 * "null"; setting them also syncs them to the account (_wz.player). */
char *wz_accounts_settings(const char *id, const char *game);
int wz_accounts_set_settings(const char *id, const char *game, const char *settings_json);
/* Save data per account (2026-11-06): progress, savegames and the
 * game's own options live in wz_accounts_save_dir(id, game) —
 * <home>/saves/<save id>/<game>/, one per account (id NULL: the current
 * player). When seat 1 changes its account, save what you have, then load
 * from the new directory. The current player is who plays when no seat
 * chose one (the launcher's player switch sets it; a game whose seat 1
 * picks another account calls wz_accounts_set_active). */
char *wz_accounts_active(void);                      /* "primary" or a local id */
int wz_accounts_set_active(const char *id);
char *wz_accounts_save_dir(const char *id, const char *game);   /* created; NULL on error */
/* Saves of an older version (one folder for everybody): the first account
 * that asks gets a copy, once. 1 copied, 0 nothing to do, -1 error. */
int wz_accounts_adopt_legacy_saves(const char *id, const char *game, const char *legacy_dir);
/* The further accounts playing on this client's machine (JSON ["id", ...]),
 * named to the server with the next wz_host/wz_join. Registered accounts only. */
int wz_set_local_players(wz_client *c, const char *ids_json);

/* ---- sync: settings, progress and savegames ----------------------------- */
/*
 * Per (account, game): a local cache that always works and a journal of
 * writes for the server. account NULL = "primary". Flow (docs/integration.md,
 * "Sync"): wz_sync_fetch while loading → if "needs_prompt", ask "Use the newer
 * progress from <device>?" → wz_sync_resolve; save with wz_sync_set; on quit,
 * if wz_sync_has_local_changes, ask "Upload your progress?" → wz_sync_upload.
 * Settings (queue=1) and reserved keys ("_wz.prefs", "_wz.warp", "_wz.player")
 * upload without asking. Choices: "use_remote", "keep_local", "newest".
 */
char *wz_sync_fetch(const char *account, const char *game, const char *server);  /* BLOCKS. JSON FetchReport + "needs_prompt", "newest_pending" */
int wz_sync_resolve(const char *account, const char *game, const char *choice, const char *key); /* key NULL: every pending value */
char *wz_sync_get(const char *account, const char *game, const char *key);       /* JSON value, "null" if unset */
int wz_sync_set(const char *account, const char *game, const char *key, const char *value_json, int queue); /* "null" deletes */
int wz_sync_has_local_changes(const char *account, const char *game);            /* 1, 0, -1 */
char *wz_sync_upload(const char *account, const char *game, const char *server); /* BLOCKS. Approve local changes + flush: JSON FlushReport */
char *wz_sync_flush(const char *account, const char *game, const char *server);  /* BLOCKS. Send queued writes: JSON FlushReport */
char *wz_sync_flush_all(const char *server);         /* BLOCKS. Every account and game (what the launcher does) */
char *wz_sync_status(const char *account, const char *game);  /* JSON {"changed","queued","pending","saves","prefs",...} */
int wz_sync_set_prefs(const char *account, const char *game, const char *prefs_json); /* {"download": "ask"|"always", "upload": ...} */
/* Savegames: listed with the cloud's (JSON [{"name","state": "local"|"cloud"|"synced"|
 * "local_newer"|"cloud_newer"|"conflict","meta","size","local": path|null,...}]). */
char *wz_sync_saves(const char *account, const char *game);
/* Store a save (copied from path); meta_json {"title","playtime","progress"} or NULL.
 * Uploaded with wz_sync_upload / wz_sync_upload_blob (or at once with "always"). */
int wz_sync_put_blob(const char *account, const char *game, const char *name, const char *path, const char *meta_json);
char *wz_sync_upload_blob(const char *account, const char *game, const char *name, const char *server); /* BLOCKS */
char *wz_sync_download_blob(const char *account, const char *game, const char *name, const char *server); /* BLOCKS. JSON path */
int wz_sync_resolve_save(const char *account, const char *game, const char *name, const char *choice, const char *server); /* BLOCKS for use_remote */
int wz_sync_delete_blob(const char *account, const char *game, const char *name, int cloud); /* cloud=1: from the account too */

/* ---- friends and achievements ------------------------------------------ */
/*
 * Friends and presence belong to the account and its server. account NULL =
 * "primary"; server NULL = the account's own. Everything here BLOCKS unless it
 * says otherwise. JSON shapes are those of docs/api.md (FriendList,
 * {"status":"sent"|"friends","id"}, {"code"}). Friend requests carry no text.
 * With a client running, friends' events arrive as WZ_EVENT_FRIEND_*.
 */
void wz_request_friends(wz_client *c);               /* does not block: WZ_EVENT_FRIENDS */
void wz_set_presence(wz_client *c, const char *game);/* does not block: what friends see you play; NULL: nothing */
void wz_set_appear_offline(wz_client *c, int hide);  /* does not block */
/* does not block. Away (server 0.3.101): online, but no quick answer to expect. Not stored:
 * it ends with wz_set_away(c, 0) or when the account's last client goes offline. */
void wz_set_away(wz_client *c, int away);
char *wz_friends_list(const char *account, const char *server);
/* Exactly one of username and code. A blocked account sees "sent" like anybody else. */
char *wz_friends_request(const char *account, const char *username, const char *code, const char *server);
int wz_friends_answer(const char *account, int64_t id, int accept, const char *server); /* the sender can withdraw with accept=0 */
int wz_friends_remove(const char *account, const char *username, const char *server);
int wz_friends_block(const char *account, const char *username, const char *server);    /* also ends a friendship */
int wz_friends_unblock(const char *account, const char *username, const char *server);
char *wz_friends_code(const char *account, int rotate, const char *server);             /* rotate=1: a new code */
/* game NULL: not playing. appear_offline: 1, 0, or -1 to keep the setting. */
int wz_presence_set(const char *account, const char *game, int appear_offline, const char *server);

/*
 * Achievements are earned per seat, on the seat's account, offline too: an unlock goes
 * into the account's journal at once and is sent in the background whenever a server
 * answers (and by the launcher). Neither of these blocks. account: a local id or a
 * server account id as text (a seat's "account"), NULL = "primary". Returns 1 when it
 * is new on this machine, so show it once; 0 when it is not, or the account is not on
 * this machine; -1 on error. Ids come from your descriptor's [[achievements]].
 * Do not unlock from the simulation while a replay plays or a spectator watches:
 * wz_achievements_mute(game, 1) makes sure of it.
 */
int wz_achievement_unlock(const char *game, const char *account, const char *id);
/* Everybody on a seat who plays on this machine. Returns how many got it for the first time. */
int wz_achievement_unlock_seat(const char *game, const wz_seats *seats, uint32_t seat, uint16_t machine, const char *id);
/* scope = "group": the players of these seats who play on this machine (the two of four who
 * took part). scope = "game": everybody on a seat, spectators not. Every machine of an online
 * game makes the same call; each unlocks for its own players. Returns how many are new. */
int wz_achievement_unlock_seats(const char *game, const wz_seats *seats, const uint32_t *which, size_t count, uint16_t machine, const char *id);
int wz_achievement_unlock_game(const char *game, const wz_seats *seats, uint16_t machine, const char *id);
/* Progress towards an achievement with a goal ("win 100 matches", levels of one
 * series): the highest value counts. goal: the descriptor's goal (0 = only record),
 * so reaching it unlocks at once; the server unlocks at the goal too. Returns 1 when
 * that made it newly earned here, 0 when not, -1 on error. Never blocks. */
int wz_achievement_progress(const char *game, const char *account, const char *id, uint32_t value, uint32_t goal);
int wz_achievement_progress_seat(const char *game, const wz_seats *seats, uint32_t seat, uint16_t machine, const char *id, uint32_t value, uint32_t goal);
int64_t wz_achievement_progress_get(const char *game, const char *account, const char *id); /* this machine; -1 on error */
void wz_achievements_mute(const char *game, int muted);
char *wz_achievements_list(const char *game, const char *account); /* JSON [{"id","at","sent","refused"}]: this machine */
int wz_achievements_flush(const char *game, const char *server);   /* BLOCKS. Unlocks still waiting, -1 on error */
/* At quit: BLOCKS up to timeout_ms while a background send is under way (an unlock on the
 * last tick), then stops the sender. Unlocks still waiting (they keep in the journal for the
 * next run or the launcher), -1 on error. 2000 is plenty. */
int wz_achievements_shutdown(const char *game, uint32_t timeout_ms);
char *wz_achievements_of(const char *username, const char *game, const char *server); /* BLOCKS. Public, game may be NULL */
/* BLOCKS. Public: {"game","players","earned":{id: count}}; rarity = earned[id] / players. */
char *wz_achievements_stats(const char *game, const char *server);

/* ---- crash, problem and idea reports ----------------------------------- */

/* kind: "crash" (the game died), "bug" (something failed that should not:
 * a corrupt save, a failed load, an assertion) or "idea". title is one
 * line and stays the same for the same fault (put varying parts such as
 * addresses into detail): identical titles are counted, not repeated.
 * detail: stack, log lines, steps; at most 16 KiB. The home directory and
 * login name are removed before anything is sent. Report real faults only,
 * never ordinary player mistakes, and never passwords or tokens.
 *
 * wz_report sends in the background for this client's game and version and
 * never blocks; nothing comes back. */
void wz_report(wz_client *c, const char *kind, const char *title, const char *detail);

/* The same without a client, for crash handlers and for reporting a crash on
 * the next start (write it to a file when the game dies, send it then).
 * Blocks until the server answered (connect timeout 10 s). server NULL:
 * $WARPZONE_SERVER, else the default server. Returns 0 when the server took
 * it, -1 on failure (wz_last_error). Not async-signal-safe: do not call it
 * from a signal handler. */
int wz_report_problem(const char *server, const char *game, const char *game_version, const char *kind, const char *title, const char *detail);

/* ======================================================================== *
 * warpzone-kit: the baseline helpers (docs/kit.md). Glyphs, input mode,    *
 * common settings, warp launch and game switching, seats. None of these    *
 * need a wz_client. Data travels as JSON where structs would be heavy.     *
 * ======================================================================== */

/* ---- controller glyphs ------------------------------------------------- */

/* Controller families (for glyph labels and shapes). */
#define WZ_PAD_XBOX 0
#define WZ_PAD_PLAYSTATION 1
#define WZ_PAD_NINTENDO 2

typedef struct wz_glyph_style {
    uint32_t family;   /* WZ_PAD_* */
    int pixel_art;     /* 1: no anti-aliasing, bitmap-font labels (retro games) */
    int dark;          /* 1: dark discs with coloured letters (Xbox One style) */
    int pressed;       /* 1: drawn held down (darker) */
} wz_glyph_style;

/* Glyphs by name (style NULL = Xbox, anti-aliased):
 *   buttons by position: "south" "east" "west" "north" (or "a" "b" "x" "y"),
 *     "lb" "rb" "lt" "rt" "view" "menu" "guide" "touchpad"
 *   "dpad", "dpad-up|down|left|right|updown|leftright|all"
 *   "ls", "rs", with "-up|down|left|right|updown|leftright|all|press"
 *   "key:esc|enter|space|tab|backspace|shift|ctrl|alt|up|down|left|right",
 *     "key:f1".."key:f24", "key:A", "key:PgUp" (any label)
 *   "mouse:left|right|middle|wheel|move"
 * "south" is A on Xbox, Cross on PlayStation and B on Nintendo. */

/* Width in pixels of the glyph drawn height pixels tall; 0 if the name is unknown. */
uint32_t wz_glyph_width(const char *name, uint32_t height, const wz_glyph_style *style);

/* Rasterise into rgba: width*height*4 bytes, straight alpha, rows top to
 * bottom. Returns the width, 0 on error (unknown name, cap too small). */
uint32_t wz_glyph_render(const char *name, uint32_t height, const wz_glyph_style *style, uint8_t *rgba, size_t cap);

/* Many glyphs in one image. names: comma- or newline-separated, NULL = every
 * controller glyph. NULL on error. */
typedef struct wz_glyph_atlas wz_glyph_atlas;
wz_glyph_atlas *wz_glyph_atlas_build(const char *names, uint32_t height, const wz_glyph_style *style);
void wz_glyph_atlas_size(const wz_glyph_atlas *a, uint32_t *width, uint32_t *height);
const uint8_t *wz_glyph_atlas_pixels(const wz_glyph_atlas *a);   /* RGBA8, valid until free */
int wz_glyph_atlas_find(const wz_glyph_atlas *a, const char *name, uint32_t *x, uint32_t *y, uint32_t *w, uint32_t *h);
void wz_glyph_atlas_free(wz_glyph_atlas *a);

/* Controller family from an SDL GUID string, a controller name, or USB ids. */
uint32_t wz_pad_family_from_guid(const char *sdl_guid);
uint32_t wz_pad_family_from_name(const char *name);
uint32_t wz_pad_family_from_ids(uint16_t vendor, uint16_t product);

/* ---- input mode -------------------------------------------------------- */

/* Which input the player uses now. A connected controller shows controller
 * glyphs until keyboard or mouse are used; then the last used kind wins. */
typedef struct wz_input_tracker wz_input_tracker;
wz_input_tracker *wz_input_tracker_new(int touch_device);   /* 1 on Android */
void wz_input_tracker_free(wz_input_tracker *m);
void wz_input_pad_connected(wz_input_tracker *m, uint32_t family);
void wz_input_pad_disconnected(wz_input_tracker *m);
void wz_input_pad(wz_input_tracker *m, uint32_t family);  /* any button, stick beyond dead zone */
void wz_input_key(wz_input_tracker *m);
void wz_input_mouse_moved(wz_input_tracker *m, float dx, float dy);
void wz_input_mouse_button(wz_input_tracker *m);
void wz_input_touch(wz_input_tracker *m);
int wz_input_mode(wz_input_tracker *m);      /* 0 controller, 1 keyboard+mouse, 2 touch */
int wz_input_hints(wz_input_tracker *m);     /* 0 none (mouse/touch), 1 keycaps, 2 controller glyphs */
uint32_t wz_input_family(wz_input_tracker *m);
int wz_input_changed(wz_input_tracker *m);   /* 1 once after the mode changed: relayout hints */

/* ---- common settings --------------------------------------------------- */

/* <home>/settings.json (or $WARPZONE_SETTINGS) with defaults filled in:
 * {"display":"borderless"|"fullscreen"|"windowed","resolution":"desktop"|[w,h],
 *  "vsync":true,"volume":{"master":1,"music":0.8,"effects":1},"language":"auto"} */
size_t wz_settings_json(char *buf, size_t cap);
/* Perceptual volume (0..1) to amplitude: v*v, the same curve in every game. */
float wz_volume_gain(float volume);
float wz_settings_music_gain(void);     /* master x music, as amplitude */
float wz_settings_effects_gain(void);

/* ---- warp mode and game switching -------------------------------------- */

/* --warpzone-warp, --warpzone-players, --warpzone-handoff (and the join
 * arguments): {"warp":bool,"players":["primary",...],"handoff_path":str|null,
 * "handoff":{"from","to","players":[{"account","device","seat"}],"room":{"id","host"}|null,"created"}|null,
 * "join":str|null,"host":bool,"code":str|null,
 * "party":[{"account","device","seat"}] (WARPZONE_PARTY),
 * "inputs":[{"device","key","label"?,"plays":"account"|"guest"|"nobody","account"?}]
 * (the inputs that already answered Who plays?: the hand-off's, else WARPZONE_INPUTS; 0.3.46)}. "warp" is also true for a
 * start without any Warpzone argument when the player turned on "Start games
 * in warp mode" (settings.json "warp_by_default"; WARPZONE_WARP=0 overrides).
 * "vanilla":bool (0.3.48): vanilla mode, and then "warp" is always false. */
size_t wz_warp_launch_json(int argc, const char *const *argv, char *buf, size_t cap);

/* Vanilla mode (0.3.48): 1 when started with --warpzone-vanilla (in argv;
 * argv NULL = environment only; on Android also in WARPZONE_ARGS, one per
 * line) or WARPZONE_VANILLA=1 — the launcher's Vanilla button (Android: the
 * warpzone.vanilla extra), the Steam tool "Warpzone (vanilla)". The game then looks
 * like the original: no warp UI, no Warpzone integration, no enhancements. */
int wz_vanilla(int argc, const char *const *argv);

/* Games every machine of the group can play, from the catalog cache
 * (<home>/catalog.json): [{"id","name","installed"}]. remote_json: the
 * playable lists of the other machines, [["id",...],...] or NULL. The scan
 * for game data behind it (about a second) is kept for a minute and then
 * renewed in the background; wz_warp_launch_json starts it in warp mode, so
 * only a game that calls this before ever reading its launch waits for it.
 * Online, games with features.warp_online = false are left out. */
size_t wz_warp_switchable_json(const char *current_game, const char *remote_json, char *buf, size_t cap);
/* This machine's playable game ids (send them to the host): ["id",...] */
size_t wz_warp_playable_json(char *buf, size_t cap);

/* Android (0.3.62): the switch list comes from the launcher (it passes
 * --warpzone-games=<json> in warpzone.args on every start), and
 * wz_warp_switch asks the launcher to start `to` with an intent (action
 * gg.warpzone.launcher.WARP, extra "warpzone.handoff": the hand-off
 * JSON); the launcher installs `to` if needed and starts it with
 * --warpzone-warp --warpzone-handoff-json=<json>. Give the library the Java
 * VM and the activity once at start (SDL: SDL_AndroidGetJNIEnv()'s
 * GetJavaVM and SDL_AndroidGetActivity(); android-activity: vm_as_ptr(),
 * activity_as_ptr()); without it the library finds the VM itself and uses
 * the application context. 0, or -1 (wz_last_error; off Android always). */
int wz_android_set_context(void *java_vm, void *activity);

/* Write the hand-off and start `to` (through the launcher when present).
 * players_json: [{"account","device","seat"}]; room_json: null or
 * {"id","host","code"?,"invite"?} — a guest switching classic on Go passes
 * the room, code and invite of the group's Room message (0.3.31), so it gets
 * into an unlisted room. 0: started, exit now; -1: error (wz_last_error). */
int wz_warp_switch(const char *from, const char *to, const char *players_json, const char *room_json);
/* The same, handing the answered inputs on (0.3.46): inputs_json as "inputs"
 * of wz_warp_launch_json (NULL = none); the target asks Who plays? only of
 * the inputs not in it. */
int wz_warp_switch_with_inputs(const char *from, const char *to, const char *players_json, const char *room_json, const char *inputs_json);

/* ---- seamless warp: switch games without a gap (docs/kit.md#seamless-switching)
 *
 * A = the game being left, B = the game switched to. A starts B in standby
 * and plays on; B starts hidden (no window shown, no sound, no input), loads
 * the players' last save of B, joins B's room and says ready; A tells it to
 * take over; B shows itself and unpauses; A hides, mutes, saves in the
 * background and exits. Anything going wrong before the take-over: A plays on.
 * Desktop only. Online the host coordinates with wz_warp_group_* over the
 * warp channel (255, reliable, JSON):
 *   host -> all  {"type":"prepare","switch":id,"to":game,"room":room}
 *   host -> all  {"type":"room","switch":id,"room":room}   (when prepare's room was "")
 *   guest -> host {"type":"ready","switch":id,"seamless":bool}  (wz_warp_ready_json)
 *   host -> all  {"type":"go","switch":id}
 *   anyone       {"type":"abort","switch":id,"reason":text}
 * A guest that cannot switch seamlessly (wz_warp_seamless_supported == 0)
 * answers ready with seamless=false at once and does the classic
 * wz_warp_switch on "go".
 * B's room: a room closes with the client that hosted it, so the host's own
 * B hosts it. The host sends prepare with room "" and begins A with
 * {"id":"","host":true}; its B (wz_warp_standby_hosts_room) hosts a new room
 * and calls wz_warp_standby_set_live_room with ROOM_HOSTED's id, code and
 * invite; the host's A sees it in wz_warp_out_room_json and sends
 * wz_warp_group_send_room's "room" message. A guest begins A with
 * {"id":"","host":false}, passes "room" on with wz_warp_out_room_message, and
 * its B joins once wz_warp_standby_room_json is not "": wz_join(room, code,
 * secret) or wz_handle_launch(invite). Without code or invite guests cannot
 * get into an unlisted room. Only ever one process of an identity in a room:
 * A must not host or join B's room (two hosts of one identity make the guests
 * flip between them). Rooms are a star: guests reach only the host. */

/* B, at every start: this build can start in standby. 0 / -1. */
int wz_warp_seamless_declare(const char *game, const char *version);
/* 1 when `game` declared it from its current install on this machine. */
int wz_warp_seamless_supported(const char *game);
/* 1 while another process of `game` is still writing its save. */
int wz_warp_seamless_save_pending(const char *game);

typedef struct WzWarpOut wz_warp_out;
/* A: start `to` in standby (same arguments as wz_warp_switch; switch_id: the
 * host's id from "prepare", or NULL for a new one). NULL: not possible
 * (wz_last_error) -- use wz_warp_switch instead. */
wz_warp_out *wz_warp_out_begin(const char *from, const char *to, const char *players_json, const char *room_json, const char *switch_id);
/* The same, handing the answered inputs on (0.3.46, as wz_warp_switch_with_inputs). */
wz_warp_out *wz_warp_out_begin_with_inputs(const char *from, const char *to, const char *players_json, const char *room_json, const char *switch_id, const char *inputs_json);
/* Every frame. 0: B is loading (play on), 1: B is ready (offline: call
 * wz_warp_out_take_over; online: tell the group), 2: B took over -- hide the
 * window, mute, stop input, then wz_warp_out_saving, save, wz_warp_out_done
 * and exit. -1: the switch failed, play on (wz_warp_out_error says why), then
 * wz_warp_out_done to free it. */
int wz_warp_out_poll(wz_warp_out *o);
size_t wz_warp_out_error(const wz_warp_out *o, char *buf, size_t cap);
size_t wz_warp_out_id(const wz_warp_out *o, char *buf, size_t cap);
/* Host: B's room id once the host's B hosted it, "" meanwhile. */
size_t wz_warp_out_room(const wz_warp_out *o, char *buf, size_t cap);
/* Guest: B's room from the host's "room" message (code may be NULL). 0 / -1. */
int wz_warp_out_set_room(wz_warp_out *o, const char *room, const char *code);
/* Host: B's room as {"room","code","invite"} once its B hosted it, "" meanwhile. */
size_t wz_warp_out_room_json(const wz_warp_out *o, char *buf, size_t cap);
/* Guest: B's room with code and invite (both may be NULL). 0 / -1. */
int wz_warp_out_set_live_room(wz_warp_out *o, const char *room, const char *code, const char *invite);
/* Guest: hand the host's "room" message (or a "prepare" naming a room) to B as
 * received. 0 / -1. */
int wz_warp_out_room_message(wz_warp_out *o, const uint8_t *data, size_t len);
void wz_warp_out_take_over(wz_warp_out *o);
void wz_warp_out_abort(wz_warp_out *o, const char *reason);
/* Hidden, saving now (detail "" and progress < 0 when unknown; may be
 * called again to update). Keep polling (at least every 0.5 s) while saving. */
void wz_warp_out_saving(wz_warp_out *o, const char *detail, float progress);
/* The line to show while B loads: "Jedi Knight II lädt den Spielstand … · 7 s"; "" = none. */
size_t wz_warp_out_status_line(const wz_warp_out *o, char *buf, size_t cap);
/* Saved: say so and free `o`; exit after this. */
void wz_warp_out_done(wz_warp_out *o);

typedef struct WzWarpStandby wz_warp_standby;
/* B: non-NULL when this start is a seamless switch -- start hidden, muted,
 * without input. Writes the first status at once. */
wz_warp_standby *wz_warp_standby_open(int argc, const char *const *argv, const char *game);
/* phase: "starting", "waiting_for_save", "loading", "connecting",
 * "waiting_for_players"; detail: the game's own short line or ""; progress
 * 0..1 or < 0 when unknown. 0 / -1. */
int wz_warp_standby_report(wz_warp_standby *sb, const char *phase, const char *detail, float progress);
/* 1: another process of this game is still saving -- wait before loading. */
int wz_warp_standby_previous_save_pending(const wz_warp_standby *sb);
/* 1: this machine hosts B's room -- host a new one, then wz_warp_standby_set_room. */
int wz_warp_standby_hosts_room(const wz_warp_standby *sb);
/* The room to join: the hand-off's, else the host's once it arrived; "" meanwhile
 * (stay "connecting" and poll on) and always offline. */
size_t wz_warp_standby_room(const wz_warp_standby *sb, char *buf, size_t cap);
/* The host's B hosted B's room: its id and join code (may be NULL). 0 / -1. */
int wz_warp_standby_set_room(wz_warp_standby *sb, const char *room, const char *code);
/* The room to join as {"room","code","invite"} (code, invite may be missing), "" meanwhile. */
size_t wz_warp_standby_room_json(const wz_warp_standby *sb, char *buf, size_t cap);
/* The host's B hosted B's room: ROOM_HOSTED's id, code and invite (may be NULL). 0 / -1. */
int wz_warp_standby_set_live_room(wz_warp_standby *sb, const char *room, const char *code, const char *invite);
/* Loaded, connected, paused at the first frame. */
void wz_warp_standby_ready(wz_warp_standby *sb);
/* Could not get ready: A plays on; exit after this. */
void wz_warp_standby_fail(wz_warp_standby *sb, const char *reason);
/* Every frame (at least every 0.5 s). 0: stay hidden, 1: take over now (show
 * the window, take input and sound, unpause, then wz_warp_standby_active),
 * 2: aborted -- exit quietly without saving. */
int wz_warp_standby_poll(wz_warp_standby *sb);
size_t wz_warp_standby_abort_reason(const wz_warp_standby *sb, char *buf, size_t cap);
void wz_warp_standby_active(wz_warp_standby *sb);
/* After the take-over, while the previous game saves: "Tiberian Sun speichert … · 3 s"; "" = none. Keep polling. */
size_t wz_warp_standby_status_line(const wz_warp_standby *sb, char *buf, size_t cap);
void wz_warp_standby_free(wz_warp_standby *sb);

typedef struct WzWarpGroup wz_warp_group;
/* Host: a seamless switch of the room's peers (ids comma-separated) to `to`;
 * `room` B's room, or "" / NULL when the host's B is to host it (then
 * wz_warp_group_set_room). Writes the "prepare" message to send. */
wz_warp_group *wz_warp_group_new(const char *to, const char *room, const char *peers_csv, char *prepare, size_t cap);
size_t wz_warp_group_id(const wz_warp_group *g, char *buf, size_t cap);
/* A warp-channel message from `peer`, and wz_warp_group_local_ready when this
 * machine's B is ready, wz_warp_group_peer_left when a peer leaves.
 * 0: nothing yet, 1: everybody ready -- send go, take over; 2: aborted -- send abort, play on. */
int wz_warp_group_message(wz_warp_group *g, const char *peer, const uint8_t *data, size_t len);
int wz_warp_group_local_ready(wz_warp_group *g);
int wz_warp_group_peer_left(wz_warp_group *g, const char *peer);
/* 1: that peer switches the classic way. */
int wz_warp_group_is_classic(const wz_warp_group *g, const char *peer);
/* B's room is hosted (wz_warp_out_room): writes the "room" message to send to all peers. */
size_t wz_warp_group_set_room(wz_warp_group *g, const char *room, char *buf, size_t cap);
/* The same with the room's code and invite (wz_warp_out_room_json), so guests
 * get into an unlisted room: use this one. */
size_t wz_warp_group_send_room(wz_warp_group *g, const char *room, const char *code, const char *invite, char *buf, size_t cap);
size_t wz_warp_group_go_json(const wz_warp_group *g, char *buf, size_t cap);
size_t wz_warp_group_abort_json(wz_warp_group *g, const char *reason, char *buf, size_t cap);
/* "Jedi Knight II ist bereit, wartet auf 2 weitere Spieler …"; "" = none. */
size_t wz_warp_group_status_line(const wz_warp_group *g, char *buf, size_t cap);
void wz_warp_group_free(wz_warp_group *g);
/* Guest: the "ready" answer. */
size_t wz_warp_ready_json(const char *switch_id, int seamless, char *buf, size_t cap);

/* Key of a player set for the synced warp state "_wz.warp": accounts comma-separated. */
size_t wz_warp_player_set_key(const char *accounts_csv, char *buf, size_t cap);

/* The warp menu's actions with their glyph names, the same in every game:
 * {"bindings":[{"action":"resume","label":"Resume","button":"south","key":"key:esc","hold":false},...],"hold_ms":800}
 * Labels are in the player's language. */
size_t wz_warp_menu_bindings_json(char *buf, size_t cap);

/* ---- seats: resilient multiplayer -------------------------------------- */

/* The seat model (docs/kit.md#seats). machine: 0 = host / local game.
 * config_json NULL = defaults, else {"max_seats":0,"max_players":0,
 * "pause_on_lost":true,"lost_policy":"wait"|"idle"|{"ai":{"level":n}},
 * "join_takes_ai":true,"join_adds_seats":false,"default_merge":"any_press"}. */
wz_seats *wz_seats_new(uint16_t machine, const char *config_json);
void wz_seats_free(wz_seats *s);

/* Apply one command (send it through your network layer first in online
 * games, and apply it at the same frame everywhere). Examples:
 *   {"add_seat":{"control":"idle"}}  {"remove_seat":{"seat":1}}
 *   {"join":{"machine":0,"slot":0,"account":"primary","name":"Ada","seat":"auto"}}
 *   {"take":{"player":0,"seat":1}}  {"share":{"player":1,"seat":1}}  {"release":{"player":0}}
 *   {"swap":{"a":0,"b":1}}
 *   {"set_ai":{"seat":1,"level":2}}  {"set_idle":{"seat":1}}  {"leave":{"player":3}}
 *   {"lost":{"device":0}}  {"lost":{"peer":2}}  {"back":{"peer":2}}
 *   {"pause":{"by":0}}  "resume"
 * Warp menu (docs/warp-menu.md): {"take_also":{"player":0,"seat":2}} (one
 * player on several figures)  {"let_go":{"player":0,"seat":2}}
 *   {"set_when_idle":{"seat":2,"when":"ai"|"stand_still"}}  "add_shared_ai"
 *   {"set_ai_shared":{"seat":2}}  {"set_ai_all":{"level":1}}
 *   {"devices_changed":{"machine":1}}  {"close_menu":{"player":0}} (runs on
 *   once every open warp menu is closed)
 * 0 ok, -1 error (wz_last_error). */
int wz_seats_apply(wz_seats *s, const char *command_json);

/* Next event as JSON, e.g. {"control_changed":{"seat":0,"before":"idle","after":{"players":[0]}}},
 * {"paused":{"disconnected":{"device":0}}}, "resumed". Returns its length,
 * 0 when there is none; when cap is too small nothing is taken: call again. */
size_t wz_seats_next_event(wz_seats *s, char *buf, size_t cap);

/* The deterministic state (rollback snapshots, late joiners) and back. */
size_t wz_seats_state_json(wz_seats *s, char *buf, size_t cap);
int wz_seats_restore(wz_seats *s, const char *state_json);
uint64_t wz_seats_checksum(wz_seats *s);

int wz_seats_paused(wz_seats *s);
uint32_t wz_seats_next_player_id(wz_seats *s);
int64_t wz_seats_seat_of(wz_seats *s, uint32_t player);              /* -1: spectating / unknown */
int64_t wz_seats_player_at(wz_seats *s, uint16_t machine, uint8_t slot);

/* Local devices: "keyboard", "touch" or "pad:<sdl guid>#<instance>".
 * connected: 0 known; 1 a new player, *slot set (send a "join" with it);
 *            2 a lost player came back: cmd holds the "back" command to apply.
 * disconnected: 1 cmd holds the "lost" command to apply, 0 nothing to do. */
int wz_seats_device_connected(wz_seats *s, const char *device, uint8_t *slot, char *cmd, size_t cap);
int wz_seats_device_disconnected(wz_seats *s, const char *device, char *cmd, size_t cap);
int64_t wz_seats_player_of_device(wz_seats *s, const char *device);

/* Archon mode for button bit masks: merge the inputs of a seat's players by
 * its merge policy (call once per seat per simulated frame). */
uint64_t wz_seats_merge_buttons(wz_seats *s, uint32_t seat, const uint32_t *players, const uint64_t *buttons, size_t n);

/* ---- the warp menu (docs/warp-menu.md, docs/kit.md#the-warp-menu) ------- */
/*
 * The same menu in every game, drawn by the game in its own style. The model
 * decides tabs, rows, focus, value lists, dialogs, the figure cards and the
 * keyboard; the game draws wz_warpui_view_json, feeds input and carries out the
 * events (route seat commands and option changes through the network, apply
 * them at once, autosave before what follows, warp, load). JSON = the Rust
 * types of warpzone_kit::warp_ui, serialised.
 */
typedef struct WzWarpUi wz_warpui;
typedef struct WzWarpSaves wz_warp_saves;

/* setup: {"game","tree":{"nodes":[{"option":{"id","label","help","values":[{"id","label"}],
 * "default","applies":"now"|"next_round"|"at_start","per_player":bool,"map":bool,
 * "when":[{"option","any_of":[..]}]}} | {"submenu":{"id","label","children":[..],"toggle":"<option>"}}],
 * "summary":["<option>",..]},"figure_options":[{"id","label","values":[..],
 * "place":"main"|"team"|"look","unique":bool}],"ai_levels":["Easy",..],
 * "main_account_holds":["Campaign",..],"machine":0} */
wz_warpui *wz_warpui_new(const char *setup_json);
void wz_warpui_free(wz_warpui *u);
/* what: "seats" (wz_seats_state_json), "inputs", "accounts", "main", "figures",
 * "saves" (wz_warp_saves_list_json), "switch" ({"list":..,"columns":4}), "options",
 * "figure_values", "remote". */
int wz_warpui_set_json(wz_warpui *u, const char *what, const char *json);
/* After applying an {"option":..} event's change in the game. Returns 1 if it changed. */
int wz_warpui_apply_option(wz_warpui *u, const char *change_json);
/* player: who opened it (-1 unknown); tab: NULL, or "players" when a controller
 * was plugged in or out ("mode", "saves", "switch"). */
int wz_warpui_open(wz_warpui *u, int64_t player, const char *tab);
int wz_warpui_is_open(wz_warpui *u);
/* intent: up down left right accept back restart main_menu prev_tab next_tab start view;
 * source: 0 controller, 1 keyboard, 2 mouse/touch. controller: its input key. */
int wz_warpui_input(wz_warpui *u, const char *controller, const char *intent, int source);
/* The intent of a glyph name ("south", "lb", "menu", "dpad-up", "key:esc"); 0 = none. */
size_t wz_warpui_intent_of_glyph(const char *glyph, char *buf, size_t cap);
/* {"tab":"mode"} {"footer":"resume"|"restart"|"main_menu"|"quit"} {"row":2,"cell":0}
 * {"step":{"row":2,"forward":true}} {"choice":3} {"choice":null} */
int wz_warpui_click(wz_warpui *u, const char *target_json);
int wz_warpui_type_text(wz_warpui *u, const char *utf8);
int wz_warpui_backspace(wz_warpui *u);
int wz_warpui_tick(wz_warpui *u, uint32_t ms);
int wz_warpui_toast(wz_warpui *u, const char *text);
int wz_warpui_remap_press(wz_warpui *u, const char *physical);
int wz_warpui_remap_button(wz_warpui *u, const char *which); /* cancel skip again reset */
int wz_warpui_show_main_switch(wz_warpui *u, uint32_t player, const char *rows_json, int has_progress);
int wz_warpui_cards_focus(wz_warpui *u, const char *controller, uint32_t seat);
size_t wz_warpui_view_json(wz_warpui *u, char *buf, size_t cap);
/* Next event, e.g. {"seat":{"pause":{"by":0}}}, {"option":{"game":{"id":"wins","value":"7"}}},
 * {"autosave":{"reason":"map_change"}}, {"map_change":{"option":"map","value":"b"}},
 * {"warp":{"game":"brawl"}}, "resume", "restart", "main_menu", "quit". 0 = none;
 * too small cap: nothing taken, its length returned. */
size_t wz_warpui_next_event(wz_warpui *u, char *buf, size_t cap);
void wz_warpui_fit_grid(uint32_t n, float width, float height, float aspect, uint32_t *cols, uint32_t *rows);
/* machines: [{"players":["Robin","Kim"]},{"players":["Noa"],"games":["brawl"]}], this machine first. */
size_t wz_warpui_switch_list_json(const char *machines_json, const char *current, const char *recent_json, char *buf, size_t cap);
/* "_wz.warp-recent" (synced per account): read the set's recent games / the value to store after a start or warp. */
size_t wz_warpui_recent_json(const char *accounts_csv, const char *values_json, char *buf, size_t cap);
size_t wz_warpui_record_played_json(const char *accounts_csv, const char *values_json, const char *game, char *buf, size_t cap);

/* Saves of the Spielstand tab: index.json + one file per save in dir; the 5 newest automatic ones stay. */
wz_warp_saves *wz_warp_saves_open(const char *dir);
void wz_warp_saves_free(wz_warp_saves *p);
size_t wz_warp_saves_list_json(wz_warp_saves *p, char *buf, size_t cap);
/* entry: {"name":null,"summary":"..","created":unix,"auto":{"reason":"warp","to":"brawl"},"seats":[..],"player_set":".."} */
int wz_warp_saves_add(wz_warp_saves *p, const char *entry_json, const uint8_t *data, size_t len, char *id_buf, size_t cap);
int64_t wz_warp_saves_read(wz_warp_saves *p, const char *id, uint8_t *buf, size_t cap);
int wz_warp_saves_rename(wz_warp_saves *p, const char *id, const char *name);
int wz_warp_saves_delete(wz_warp_saves *p, const char *id);

/* Controllers of this device and who they belong to (<home>/controllers.json, every game and the launcher). */
size_t wz_controller_key(const char *sdl_guid, const char *serial_or_null, char *buf, size_t cap);
size_t wz_controller_holder_json(const char *key, char *buf, size_t cap); /* {"account":"id"} "guest" "nobody" null */
int wz_controller_assign(const char *key, const char *holder_json, const char *label);
size_t wz_controller_remap_json(const char *key, char *buf, size_t cap);
int wz_controller_set_remap(const char *key, const char *remap_json);

/* ---- Who plays? as one big controller (0.3.46, docs/kit.md, docs/warp-menu.md §4)
 *
 * Rust warp_ui::who_plays. Every controller answers on the one drawn
 * controller: each button but Start and View is an account (A B X Y, D-pad,
 * both sticks in four directions, LB RB LT RT, L3 R3, in the accounts'
 * order), Start goes at once, View toggles the never-scrolling list (cursor
 * per input; new account, guest, link code, not playing, remap); it closes
 * by itself 3 s after every asked input chose. The game draws view_json in
 * its own style, feeds every press of every local input and the time, and
 * carries out the events.
 *
 * Buttons by name: "a" "b" "x" "y" "d_up" "d_right" "d_down" "d_left"
 * "l_up" "l_right" "l_down" "l_left" "r_up" "r_right" "r_down" "r_left"
 * "lb" "rb" "lt" "rt" "l3" "r3" "start" "view".
 * A pick: {"account":"<id>"}, {"guest":null} (a new guest), {"guest":"Gast 2"}, or null.
 */
typedef struct WzWhoPlays wz_whoplays;
/* inputs: [{"key":"<controller key>","tag":"🎮2","pad":true,"current":<pick>}],
 * keyboard/touch first; ask: NULL/"null" = everybody, else ["<key>",..] (a newly
 * plugged controller alone); accounts: [{"id","name"}] (NULL = none). */
wz_whoplays *wz_whoplays_new(const char *inputs_json, const char *ask_json, const char *accounts_json);
void wz_whoplays_free(wz_whoplays *w);
int wz_whoplays_press(wz_whoplays *w, const char *input, const char *button); /* -1: unknown button */
int wz_whoplays_tick(wz_whoplays *w, uint32_t ms);
int wz_whoplays_start(wz_whoplays *w);                 /* a click on Start */
/* After new_account / a good link_code, or a click on a name: pick_json (NULL = not playing). */
int wz_whoplays_choose(wz_whoplays *w, const char *input, const char *pick_json);
int wz_whoplays_add_account(wz_whoplays *w, const char *account_json); /* {"id","name"}: the next free button */
int wz_whoplays_set_columns(wz_whoplays *w, uint32_t columns);       /* the list's, from wz_whoplays_fit_list */
int wz_whoplays_type_text(wz_whoplays *w, const char *input, const char *utf8);
int wz_whoplays_backspace(wz_whoplays *w, const char *input);
int wz_whoplays_type_done(wz_whoplays *w, const char *input);
int wz_whoplays_is_closed(wz_whoplays *w);
/* {"view":"pad"|"list","closed","countdown":ms|null,
 *  "inputs":[{"key","tag","pad","colour":n,"asked","pick","pressed","cursor":n|null,
 *             "state":{"typing":"new_account"|"link_code"}|{"chosen":{"pick","pressed"}}|"not_playing"|"choosing"}],
 *  "accounts":[{"id","name","button":"a"|null,"chosen_by":["<key>"]}],"guests":["<key>"],
 *  "list":[{"account":0},..,"new_account","guest","link_code","not_playing","remap"],
 *  "typing":[{"input","mode","text","row","col"}],
 *  "buttons":[{"button","glyph","x","y","left","face_colour":0xRRGGBB|null,"account":id|null}],
 *  "keyboard":[[{"char":"1"},..],..,["backspace","space","done"]],
 *  "drawing":[x,y,w,h],"auto_close_ms","name_max","link_len"}
 * Button x/y are in the drawing's box (the prototype's viewBox). */
size_t wz_whoplays_view_json(wz_whoplays *w, char *buf, size_t cap);
/* Next event; 0 = none; too small cap: nothing taken, its length returned.
 * {"notice":{"moved":{"account","to","from"}}|{"button_free":"x"}|{"name_taken":"Kim"}|"link_code_short"|{"no_buttons":"⌨"}}
 * {"new_account":{"input","name"}} {"link_code":{"input","code"}} {"remap":{"input"}}
 * {"started":{"picks":[["<key>",<pick>|null],..]}}: seat them, store them
 * (wz_controller_assign) and hand them on (wz_warp_switch_with_inputs). */
size_t wz_whoplays_next_event(wz_whoplays *w, char *buf, size_t cap);
void wz_whoplays_fit_list(uint32_t n, float width, float height, float gap, uint32_t *cols, uint32_t *rows, float *entry_height);
/* A stick (-1..1, y down) as "l_up".. / "r_left".. into buf; 0 = in the dead zone. */
size_t wz_whoplays_stick_button(int left, float x, float y, char *buf, size_t cap);
/* The names' y on one side, as close to their buttons' (sorted) ys as gap allows inside lo..hi. */
void wz_whoplays_spread_labels(const float *ys, size_t n, float gap, float lo, float hi, float *out);

/* ---- replays ------------------------------------------------------------ */
/*
 * Record a game into a .wzreplay file, watch it, jump to any tick and play on from
 * there (docs/kit.md#replays). A game is a set of callbacks, called on your thread from
 * inside these functions only. Determinism rules: docs/integration.md#determinism-and-rollback.
 *
 * The state you snapshot lands in replays: refer to the player's assets by id, so that
 * nothing of the original game is in it, and to players by seat. Inputs and state must
 * not hold names or other text a player wrote: names go in the header's "participants"
 * and nowhere else, and that is what account deletion relies on.
 */
typedef struct wz_replay_input {
    uint32_t seat;
    const uint8_t *data;
    size_t len;
} wz_replay_input;

typedef struct wz_replay_game {
    void *user;  /* passed to every callback */
    /* The whole state into buf; returns its size. buf NULL: only the size. */
    size_t (*snapshot)(void *user, uint8_t *buf, size_t cap);
    /* Go back to a state; 0 when that worked. */
    int (*restore)(void *user, const uint8_t *state, size_t len);
    /* From tick to tick + 1. Seats without an input are not listed. */
    void (*step)(void *user, uint64_t tick, const wz_replay_input *inputs, size_t n);
    /* A hash of the state, equal on every platform, without names. */
    uint64_t (*checksum)(void *user);
    /* Optional: the seats changed; JSON as wz_seats_state_json, without names. */
    void (*seats_changed)(void *user, const char *seats_json);
} wz_replay_game;

/*
 * header_json: {"game","game_version","build","data_hash"?,"lockfile"?,"seed","tick_rate",
 *   "started","seats":[{"seat","team"?,"bot"}],"participants":[{"seat","account"?,"name"?}],
 *   "ranked"?,"match_id"?,"stats":[{"key"}],"map"?,"mode"?,"metadata"?:{"key":"value"}}
 *   (map and mode: the game's names, 1-64 bytes on one line; metadata: the room's, at most
 *   1024 bytes; 0.3.94, shown in lists of replays). "account" is the server's account id: without
 *   your own a server refuses the upload.
 * options_json (NULL: defaults): {"keyframe_ticks":0,"checksum_ticks":0,"flush_ticks":0,
 *   "stream":false}; 0 means every 30 s, every second and every second of game time.
 *   "stream": true when a wz_spectator_feed reads it.
 * Every tick: _input for each seat that has one (and _seat_command, _stat, _event as they
 * come), step your game, then _end_tick. seats may be NULL if you do not use wz_seats.
 * Writes the state as it is now as the first keyframe.
 */
typedef struct wz_replay_writer wz_replay_writer;
wz_replay_writer *wz_replay_writer_create(const char *path, const char *header_json, const char *options_json, const wz_replay_game *game, const wz_seats *seats);
int wz_replay_writer_input(wz_replay_writer *w, uint32_t seat, const void *data, size_t len);
int wz_replay_writer_seat_command(wz_replay_writer *w, const char *command_json); /* name and account are left out */
int wz_replay_writer_stat(wz_replay_writer *w, const char *key, double value);    /* a key from the header's "stats" */
/* kind: a slug ("kill"). json: numbers, booleans and short ids only, never text a player
 * wrote or a name: anything else is refused. */
int wz_replay_writer_event(wz_replay_writer *w, const char *kind, const char *json);
int wz_replay_writer_end_tick(wz_replay_writer *w, const wz_replay_game *game, const wz_seats *seats);
uint64_t wz_replay_writer_tick(wz_replay_writer *w);
char *wz_replay_writer_seats(wz_replay_writer *w); /* after wz_replay_resume: the new seats (give them to wz_seats_restore); else "null" */
char *wz_replay_writer_finish(wz_replay_writer *w); /* frees w. JSON {"end_tick","duration_ticks"} */

/* A file cut off mid-write reads up to its last whole chunk ("truncated" in _info). */
typedef struct wz_replay wz_replay;
wz_replay *wz_replay_open(const char *path);
void wz_replay_close(wz_replay *r);
char *wz_replay_header(wz_replay *r);  /* JSON, as header_json */
char *wz_replay_info(wz_replay *r);    /* JSON {"start_tick","end_tick","duration_ticks","truncated","keyframes":[tick,...]} */
char *wz_replay_stats(wz_replay *r);   /* JSON [{"tick","key","value"}] */
char *wz_replay_events(wz_replay *r);  /* JSON [{"tick","kind","data"}] */
int wz_replay_start(wz_replay *r, const wz_replay_game *game);  /* load the first keyframe */
int wz_replay_step(wz_replay *r, const wz_replay_game *game);   /* one tick: 1, 0 at the end, -1 on error */
int wz_replay_seek(wz_replay *r, const wz_replay_game *game, uint64_t tick); /* nearest earlier keyframe, then forward */
uint64_t wz_replay_tick(wz_replay *r);
char *wz_replay_seats(wz_replay *r);   /* JSON SeatState without names, or "null" */
/* JSON [{"tick","expected","actual"}]: where the game differed from the recording, in
 * order. Playback goes on; show that the picture cannot be trusted. */
char *wz_replay_desyncs(wz_replay *r);

/* Play on from tick with other players: goes there, gives the seats away and starts a new
 * replay at path, whose header links to this one. Not ranked, whatever this one was.
 * assignments_json: [{"seat":0,"to":{"players":[{"machine":0,"slot":0,"account":"primary",
 *   "server_account":17,"name":"Ada"}]}},{"seat":1,"to":{"bot":{"level":2}}},{"seat":2,"to":"idle"}].
 * Several players on a seat: archon mode. A seat without an entry goes idle if players had it.
 * options_json (NULL: defaults): {"parent":"<replay id on the server>","record":{...options}}.
 * The game's state is at tick afterwards; wz_replay_writer_seats has the new seats. */
wz_replay_writer *wz_replay_resume(wz_replay *r, const wz_replay_game *game, uint64_t tick, const char *assignments_json, const char *path, const char *options_json);

/* --warpzone-replay <file> and --warpzone-resume <file> --warpzone-tick <n>:
 * {"watch":{"file"}}, {"resume":{"file","tick"}} or null. */
size_t wz_replay_launch_json(int argc, const char *const *argv, char *buf, size_t cap);

/* BLOCKS. The server's replays: JSON ReplayInfo (docs/api.md). account NULL = "primary",
 * server NULL = the account's own. The server strips "participants" from what it stores. */
char *wz_replay_upload(const char *account, const char *game, const char *path, const char *server);
/* The same, naming the n winning seats for lists of replays (0.3.94). A rated ladder match's
 * replay shows its result instead. */
char *wz_replay_upload_won(const char *account, const char *game, const char *path, const uint32_t *winner, size_t n, const char *server);
char *wz_replays_list(const char *account, const char *game, int64_t before, uint32_t limit, const char *server); /* before, limit: 0 for the defaults */
char *wz_replay_info_remote(const char *account, const char *id, const char *token, const char *server);          /* token: a share token or NULL */
int wz_replay_download(const char *account, const char *id, const char *token, const char *dest, const char *server);
char *wz_replay_share(const char *account, const char *id, int revoke, const char *server); /* JSON {"token"} */
int wz_replay_delete(const char *account, const char *id, const char *server);

/* ---- spectators --------------------------------------------------------- */
/*
 * Host: a feed reads the writer (options "stream": true) and sends a delayed copy of the
 * game to whoever watches, over reliable peer traffic on WZ_SPECTATOR_CHANNEL. It never
 * touches the simulation. Call _pump every frame; add on WZ_EVENT_SPECTATOR_JOINED and
 * remove on WZ_EVENT_SPECTATOR_LEFT. delay_s: the room's spectator_delay_s, in game time;
 * a ranked header keeps at least 120 whatever this says.
 *
 * Spectator: feed WZ_SPECTATOR_CHANNEL data to wz_spectator_receive and step a game of the
 * same build with wz_spectator_advance (up to max_ticks; returns how many, -1 on error).
 */
typedef struct wz_spectator_feed wz_spectator_feed;
wz_spectator_feed *wz_spectator_feed_new(wz_replay_writer *w, uint32_t delay_s);
void wz_spectator_feed_free(wz_spectator_feed *f);
void wz_spectator_feed_add(wz_spectator_feed *f, wz_peer peer);
void wz_spectator_feed_remove(wz_spectator_feed *f, wz_peer peer);
void wz_spectator_feed_set_delay(wz_spectator_feed *f, uint32_t delay_s);
void wz_spectator_feed_pump(wz_spectator_feed *f, wz_replay_writer *w, wz_client *c);

typedef struct wz_spectator_receiver wz_spectator_receiver;
wz_spectator_receiver *wz_spectator_receiver_new(void);
void wz_spectator_receiver_free(wz_spectator_receiver *r);
int wz_spectator_receive(wz_spectator_receiver *r, const void *data, size_t len);
int64_t wz_spectator_advance(wz_spectator_receiver *r, const wz_replay_game *game, uint64_t max_ticks);
int64_t wz_spectator_tick(wz_spectator_receiver *r);  /* -1 until a keyframe is loaded */
char *wz_spectator_desyncs(wz_spectator_receiver *r); /* JSON, as wz_replay_desyncs */

/* ---- languages ---------------------------------------------------------- */
/*
 * Project Fluent catalogs (docs/kit.md#languages). The language is the launcher's setting,
 * then the system's, then English, and a key the language lacks comes from English.
 * Everything the kit labels is built in for en, de, fr, es, zh-Hans and ru, under keys
 * starting with "wz-" (wz-menu-resume, wz-tile-seat, wz-pause-menu, ...). Add your own.
 */
/* The text of key, or key itself if nobody has it. args_json: {"seat":2,"player":"Ada"} or NULL. */
size_t wz_i18n_text(const char *key, const char *args_json, char *buf, size_t cap);
int wz_i18n_add_catalog(const char *lang, const char *ftl); /* what parses is added; -1 reports the rest */
int wz_i18n_add_dir(const char *dir);                       /* every <lang>.ftl: how many, -1 on error */
size_t wz_i18n_language(char *buf, size_t cap);             /* the language shown */
void wz_i18n_set_language(const char *tag);                 /* your own option; "auto": what this machine asks for */

#ifdef __cplusplus
}
#endif

#endif /* WARPZONE_H */
