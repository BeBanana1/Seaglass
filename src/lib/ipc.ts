// Typed wrappers for the Tauri commands and events.
// Types generated from Rust by ts-rs live in `bindings/` (#44, `cargo test` writes them) and are
// re-exported here (#44, #112). The few written by hand below say why in their comment.

import { invoke, listen, type UnlistenFn } from "./transport";
import { expectTrackChange } from "./trackChange";
import type { AlbumCreditGroup } from "./bindings/AlbumCreditGroup";
import type { AlbumPage } from "./bindings/AlbumPage";
import type { AlbumRef } from "./bindings/AlbumRef";
import type { AlbumRelated } from "./bindings/AlbumRelated";
import type { CoverSizes } from "./bindings/CoverSizes";
import type { AlbumSummary } from "./bindings/AlbumSummary";
import type { ArtistExtra } from "./bindings/ArtistExtra";
import type { ArtistPage } from "./bindings/ArtistPage";
import type { ArtistRef } from "./bindings/ArtistRef";
import type { ArtistSummary } from "./bindings/ArtistSummary";
import type { AudioDevices } from "./bindings/AudioDevices";
import type { AudioParams } from "./bindings/AudioParams";
import type { BlindAnswer } from "./bindings/BlindAnswer";
import type { BlindMode } from "./bindings/BlindMode";
import type { BlindTestView } from "./bindings/BlindTestView";
import type { BlockTarget } from "./bindings/BlockTarget";
import type { Blocked } from "./bindings/Blocked";
import type { CleanupReport } from "./bindings/CleanupReport";
import type { ContributorPage } from "./bindings/ContributorPage";
import type { CustomSmartList } from "./bindings/CustomSmartList";
import type { CustomSmartListInput } from "./bindings/CustomSmartListInput";
import type { DiscordAccount } from "./bindings/DiscordAccount";
import type { EqProfile } from "./bindings/EqProfile";
import type { ExclusiveSupport } from "./bindings/ExclusiveSupport";
import type { FeedItem } from "./bindings/FeedItem";
import type { GlobalAction } from "./bindings/GlobalAction";
import type { MenuAction } from "./bindings/MenuAction";
import type { GlobalShortcutsStatus } from "./bindings/GlobalShortcutsStatus";
import type { GuestTrack } from "./bindings/GuestTrack";
import type { Highlight } from "./bindings/Highlight";
import type { HomeFeed } from "./bindings/HomeFeed";
import type { HomeLayout } from "./bindings/HomeLayout";
import type { HomeSection } from "./bindings/HomeSection";
import type { ImportPreview } from "./bindings/ImportPreview";
import type { ImportProgress } from "./bindings/ImportProgress";
import type { ImportReport } from "./bindings/ImportReport";
import type { JamGuestsUpdate } from "./bindings/JamGuestsUpdate";
import type { JamMode } from "./bindings/JamMode";
import type { JamRules } from "./bindings/JamRules";
import type { JamStatus } from "./bindings/JamStatus";
import type { Lang } from "./bindings/Lang";
import type { LanguagePref } from "./bindings/LanguagePref";
import type { LastFmStatus } from "./bindings/LastFmStatus";
import type { LaterItem } from "./bindings/LaterItem";
import type { LibraryCounts } from "./bindings/LibraryCounts";
import type { LibraryExportProgress } from "./bindings/LibraryExportProgress";
import type { HistoryImport } from "./bindings/HistoryImport";
import type { LibraryExportReport } from "./bindings/LibraryExportReport";
import type { LibraryList } from "./bindings/LibraryList";
import type { LikeTarget } from "./bindings/LikeTarget";
import type { LikedIds } from "./bindings/LikedIds";
import type { LinkPrefill } from "./bindings/LinkPrefill";
import type { LinkTarget } from "./bindings/LinkTarget";
import type { LinkedComputer } from "./bindings/LinkedComputer";
import type { ListOp } from "./bindings/ListOp";
import type { ListOpsResult } from "./bindings/ListOpsResult";
import type { ListPlan } from "./bindings/ListPlan";
import type { ListSort } from "./bindings/ListSort";
import type { ListenBrainzStatus } from "./bindings/ListenBrainzStatus";
import type { LoginMethod } from "./bindings/LoginMethod";
import type { Lyrics } from "./bindings/Lyrics";
import type { LyricsSide } from "./bindings/LyricsSide";
import type { MixPage } from "./bindings/MixPage";
import type { MixSummary } from "./bindings/MixSummary";
import type { Pin } from "./bindings/Pin";
import type { PlayCountOp } from "./bindings/PlayCountOp";
import type { PlayHistory } from "./bindings/PlayHistory";
import type { PlaySource } from "./bindings/PlaySource";
import type { PlayStats } from "./bindings/PlayStats";
import type { PlaybackSettings } from "./bindings/PlaybackSettings";
import type { PlaybackTarget } from "./bindings/PlaybackTarget";
import type { PlayerState } from "./bindings/PlayerState";
import type { PlaylistFolder } from "./bindings/PlaylistFolder";
import type { PlaylistItem } from "./bindings/PlaylistItem";
import type { PlaylistPage } from "./bindings/PlaylistPage";
import type { PlaylistSummary } from "./bindings/PlaylistSummary";
import type { ProjectPage } from "./bindings/ProjectPage";
import type { QrScannerDownload } from "./bindings/QrScannerDownload";
import type { QualityCap } from "./bindings/QualityCap";
import type { QueuePart } from "./bindings/QueuePart";
import type { QueueView } from "./bindings/QueueView";
import type { RadioPage } from "./bindings/RadioPage";
import type { RadioSeed } from "./bindings/RadioSeed";
import type { Recap } from "./bindings/Recap";
import type { RecapPeriod } from "./bindings/RecapPeriod";
import type { RelayChange } from "./bindings/RelayChange";
import type { RelayView } from "./bindings/RelayView";
import type { Release } from "./bindings/Release";
import type { RemoteAction } from "./bindings/RemoteAction";
import type { RemoteConnection } from "./bindings/RemoteConnection";
import type { RemoteControlSnapshot } from "./bindings/RemoteControlSnapshot";
import type { RemoteStatus } from "./bindings/RemoteStatus";
import type { RemoteView } from "./bindings/RemoteView";
import type { Repeat } from "./bindings/Repeat";
import type { ScanComputerResult } from "./bindings/ScanComputerResult";
import type { SearchResults } from "./bindings/SearchResults";
import type { SessionInfo } from "./bindings/SessionInfo";
import type { SleepRequest } from "./bindings/SleepRequest";
import type { SmartList } from "./bindings/SmartList";
import type { SmartPeriod } from "./bindings/SmartPeriod";
import type { SmartPreset } from "./bindings/SmartPreset";
import type { SmartRule } from "./bindings/SmartRule";
import type { SmartSort } from "./bindings/SmartSort";
import type { StatsPeriod } from "./bindings/StatsPeriod";
import type { StreamFormat } from "./bindings/StreamFormat";
import type { Track } from "./bindings/Track";
import type { TrackEntry } from "./bindings/TrackEntry";
import type { TrackId } from "./bindings/TrackId";
import type { TrackInfo } from "./bindings/TrackInfo";
import type { TrackSort } from "./bindings/TrackSort";
import type { UiSettings } from "./bindings/UiSettings";
import type { UpdateRefusal } from "./bindings/UpdateRefusal";
import type { Volume } from "./bindings/Volume";
import type { WhatsNew } from "./bindings/WhatsNew";

export type { AlbumContributor } from "./bindings/AlbumContributor";
export type { AlbumCreditGroup } from "./bindings/AlbumCreditGroup";
export type { AlbumPage } from "./bindings/AlbumPage";
export type { AlbumRef } from "./bindings/AlbumRef";
export type { AlbumRelated } from "./bindings/AlbumRelated";
export type { ControlStyle } from "./bindings/ControlStyle";
export type { CoverShape } from "./bindings/CoverShape";
export type { CoverSizes } from "./bindings/CoverSizes";
export type { AlbumSummary } from "./bindings/AlbumSummary";
export type { ArtistExtra } from "./bindings/ArtistExtra";
export type { ArtistPage } from "./bindings/ArtistPage";
export type { ArtistRef } from "./bindings/ArtistRef";
export type { ArtistSummary } from "./bindings/ArtistSummary";
export type { AudioDevice } from "./bindings/AudioDevice";
export type { AudioDevices } from "./bindings/AudioDevices";
export type { AudioParams } from "./bindings/AudioParams";
export type { AudioQuality } from "./bindings/AudioQuality";
export type { AudioRecap } from "./bindings/AudioRecap";
export type { BarButton } from "./bindings/BarButton";
export type { BarSignalPath } from "./bindings/BarSignalPath";
export type { Bio } from "./bindings/Bio";
export type { BioPart } from "./bindings/BioPart";
export type { BlindAnswer } from "./bindings/BlindAnswer";
export type { BlindChoice } from "./bindings/BlindChoice";
export type { BlindMode } from "./bindings/BlindMode";
export type { BlindParty } from "./bindings/BlindParty";
export type { BlindPlayer } from "./bindings/BlindPlayer";
export type { BlindPlayerResult } from "./bindings/BlindPlayerResult";
export type { BlindRoundResult } from "./bindings/BlindRoundResult";
export type { BlindTestView } from "./bindings/BlindTestView";
export type { BlockTarget } from "./bindings/BlockTarget";
export type { Blocked } from "./bindings/Blocked";
export type { CacheSize } from "./bindings/CacheSize";
export type { CapReason } from "./bindings/CapReason";
export type { CleanupItem } from "./bindings/CleanupItem";
export type { CleanupReport } from "./bindings/CleanupReport";
export type { CloseAction } from "./bindings/CloseAction";
export type { ContentFilter } from "./bindings/ContentFilter";
export type { Contribution } from "./bindings/Contribution";
export type { Contributor } from "./bindings/Contributor";
export type { ContributorPage } from "./bindings/ContributorPage";
export type { Counted } from "./bindings/Counted";
export type { CreditGroup } from "./bindings/CreditGroup";
export type { CustomSmartList } from "./bindings/CustomSmartList";
export type { CustomSmartListInput } from "./bindings/CustomSmartListInput";
export type { DiscordAccount } from "./bindings/DiscordAccount";
export type { EditionAlbum } from "./bindings/EditionAlbum";
export type { EqFilter } from "./bindings/EqFilter";
export type { EqFilterKind } from "./bindings/EqFilterKind";
export type { EqProfile } from "./bindings/EqProfile";
export type { EqSettings } from "./bindings/EqSettings";
export type { ExclusiveSupport } from "./bindings/ExclusiveSupport";
export type { FeedItem } from "./bindings/FeedItem";
export type { GlobalAction } from "./bindings/GlobalAction";
export type { IconStyle } from "./bindings/IconStyle";
export type { MenuAction } from "./bindings/MenuAction";
export type { GlobalShortcuts } from "./bindings/GlobalShortcuts";
export type { GlobalShortcutsStatus } from "./bindings/GlobalShortcutsStatus";
export type { GuestTrack } from "./bindings/GuestTrack";
export type { Highlight } from "./bindings/Highlight";
export type { HiresEdition } from "./bindings/HiresEdition";
export type { HiresUpgrade } from "./bindings/HiresUpgrade";
export type { HomeFeed } from "./bindings/HomeFeed";
export type { HomeLayout } from "./bindings/HomeLayout";
export type { HomeRow } from "./bindings/HomeRow";
export type { HomeSection } from "./bindings/HomeSection";
export type { ImportItem } from "./bindings/ImportItem";
export type { ImportPreview } from "./bindings/ImportPreview";
export type { ImportProgress } from "./bindings/ImportProgress";
export type { ImportReport } from "./bindings/ImportReport";
export type { JamConnection } from "./bindings/JamConnection";
export type { JamGuest } from "./bindings/JamGuest";
export type { JamGuestsUpdate } from "./bindings/JamGuestsUpdate";
export type { JamMode } from "./bindings/JamMode";
export type { JamRules } from "./bindings/JamRules";
export type { JamStatus } from "./bindings/JamStatus";
export type { Lang } from "./bindings/Lang";
export type { LanguagePref } from "./bindings/LanguagePref";
export type { LastFmStatus } from "./bindings/LastFmStatus";
export type { LaterItem } from "./bindings/LaterItem";
export type { LibraryCounts } from "./bindings/LibraryCounts";
export type { LibraryExportProgress } from "./bindings/LibraryExportProgress";
export type { HistoryImport } from "./bindings/HistoryImport";
export type { LibraryExportReport } from "./bindings/LibraryExportReport";
export type { LibraryList } from "./bindings/LibraryList";
export type { LibraryTree } from "./bindings/LibraryTree";
export type { LikeTarget } from "./bindings/LikeTarget";
export type { LikedIds } from "./bindings/LikedIds";
export type { LinkPrefill } from "./bindings/LinkPrefill";
export type { LinkTarget } from "./bindings/LinkTarget";
export type { LinkedComputer } from "./bindings/LinkedComputer";
export type { ListOp } from "./bindings/ListOp";
export type { ListOpsResult } from "./bindings/ListOpsResult";
export type { ListPlan } from "./bindings/ListPlan";
export type { ListSort } from "./bindings/ListSort";
export type { ListenBrainzStatus } from "./bindings/ListenBrainzStatus";
export type { LoginMethod } from "./bindings/LoginMethod";
export type { LyricLine } from "./bindings/LyricLine";
export type { Lyrics } from "./bindings/Lyrics";
export type { LyricsSide } from "./bindings/LyricsSide";
export type { LyricsSize } from "./bindings/LyricsSize";
export type { LyricsText } from "./bindings/LyricsText";
export type { MediaItem } from "./bindings/MediaItem";
export type { MixPage } from "./bindings/MixPage";
export type { MixSummary } from "./bindings/MixSummary";
export type { MobileQuality } from "./bindings/MobileQuality";
export type { Motion } from "./bindings/Motion";
export type { MpvIssue } from "./bindings/MpvIssue";
export type { Normalization } from "./bindings/Normalization";
export type { NowPlayingBackground } from "./bindings/NowPlayingBackground";
export type { NowPlayingPanel } from "./bindings/NowPlayingPanel";
export type { OutputDevice } from "./bindings/OutputDevice";
export type { Pin } from "./bindings/Pin";
export type { PlayCountOp } from "./bindings/PlayCountOp";
export type { PlayHistory } from "./bindings/PlayHistory";
export type { PlaySource } from "./bindings/PlaySource";
export type { PlayStats } from "./bindings/PlayStats";
export type { PlaybackSettings } from "./bindings/PlaybackSettings";
export type { PlaybackTarget } from "./bindings/PlaybackTarget";
export type { PlayedFormat } from "./bindings/PlayedFormat";
export type { PlayerState } from "./bindings/PlayerState";
export type { PlaylistFolder } from "./bindings/PlaylistFolder";
export type { PlaylistItem } from "./bindings/PlaylistItem";
export type { PlaylistPage } from "./bindings/PlaylistPage";
export type { PlaylistSummary } from "./bindings/PlaylistSummary";
export type { ProjectPage } from "./bindings/ProjectPage";
export type { QrScannerDownload } from "./bindings/QrScannerDownload";
export type { QualityCap } from "./bindings/QualityCap";
export type { QueuePart } from "./bindings/QueuePart";
export type { QueueView } from "./bindings/QueueView";
export type { RadioPage } from "./bindings/RadioPage";
export type { RadioSeed } from "./bindings/RadioSeed";
export type { Recap } from "./bindings/Recap";
export type { RecapPeriod } from "./bindings/RecapPeriod";
export type { RelayChange } from "./bindings/RelayChange";
export type { RelayView } from "./bindings/RelayView";
export type { Release } from "./bindings/Release";
export type { RemoteAction } from "./bindings/RemoteAction";
export type { RemoteConnection } from "./bindings/RemoteConnection";
export type { RemoteControlSnapshot } from "./bindings/RemoteControlSnapshot";
export type { RemoteStatus } from "./bindings/RemoteStatus";
export type { RemoteView } from "./bindings/RemoteView";
export type { Repeat } from "./bindings/Repeat";
export type { SuggestionInterval } from "./bindings/SuggestionInterval";
export type { SuggestionsFor } from "./bindings/SuggestionsFor";
export type { ScanComputerResult } from "./bindings/ScanComputerResult";
export type { SearchResults } from "./bindings/SearchResults";
export type { SessionInfo } from "./bindings/SessionInfo";
export type { SleepRequest } from "./bindings/SleepRequest";
export type { SleepState } from "./bindings/SleepState";
export type { SmartList } from "./bindings/SmartList";
export type { SmartPeriod } from "./bindings/SmartPeriod";
export type { SmartPreset } from "./bindings/SmartPreset";
export type { SmartRule } from "./bindings/SmartRule";
export type { SmartSort } from "./bindings/SmartSort";
export type { SortKey } from "./bindings/SortKey";
export type { StatsPeriod } from "./bindings/StatsPeriod";
export type { StreamFormat } from "./bindings/StreamFormat";
export type { TabCount } from "./bindings/TabCount";
export type { Theme } from "./bindings/Theme";
export type { ThemeMode } from "./bindings/ThemeMode";
export type { ThemeOptions } from "./bindings/ThemeOptions";
export type { Track } from "./bindings/Track";
export type { TrackEntry } from "./bindings/TrackEntry";
export type { TrackId } from "./bindings/TrackId";
export type { TrackInfo } from "./bindings/TrackInfo";
export type { TrackRows } from "./bindings/TrackRows";
export type { TrackSort } from "./bindings/TrackSort";
export type { UiSettings } from "./bindings/UiSettings";
export type { UpdateRefusal } from "./bindings/UpdateRefusal";
export type { Volume } from "./bindings/Volume";
export type { WhatsNew } from "./bindings/WhatsNew";
export type { BlindPhase } from "./bindings/BlindPhase";
export type { CleanupProposal } from "./bindings/CleanupProposal";
export type { JamInfo } from "./bindings/JamInfo";
export type { RecapTopDay } from "./bindings/RecapTopDay";

export const SMART_LISTS: SmartList[] = ["topMonth", "onRepeat", "forgotten", "neverPlayed"];

/** Key of the "Listened in Seaglass" home section. */
export const PLAY_HISTORY_KEY = "SEAGLASS_RECENT";

/** Platform of the app, decided at compile time on the Rust side. Hand-written: its Rust
 *  variants are `cfg`-gated, so a desktop `cargo test` would only generate `"desktop"`. */
export type Platform = "desktop" | "macos" | "android";

/** Hand-written: two Rust structs share this shape, updater::UpdateInfo (desktop) and
 *  pk_update::UpdateInfo (Android, with size), each compiled on its platform only. */
export interface UpdateInfo {
  version: string;
  currentVersion: string;
  notes: string | null;
  /** Android only: size of the APK in bytes, offered before it is downloaded. */
  size?: number;
  /** Desktop: installer being downloaded, `update-ready` will follow (gitea#187). */
  downloading?: boolean;
}

/** Hand-written: each sender builds its own local Toast struct (player, Jam, links,
 *  ListenBrainz), with no shared Rust type to generate from. */
export interface Toast {
  level: "error" | "info";
  message: string;
  /** Player refusal (wink gitea#399), which the UI can dress up according to the theme. */
  kind?: "unplayable" | "stopped";
}

export const commands = {
  authStatus: () => invoke<SessionInfo | null>("auth_status"),
  login: () => invoke<SessionInfo>("login"),
  /** In a window of the app, in the system browser (Linux, gitea#17), or either (macOS, #371). */
  loginMethod: () => invoke<LoginMethod>("login_method"),
  /** Opens the sign-in page in the system browser and returns its address. */
  browserLoginStart: () => invoke<string>("browser_login_start"),
  /** Address of the page TIDAL redirected to after sign-in. */
  browserLoginFinish: (redirect: string) =>
    invoke<SessionInfo>("browser_login_finish", { redirect }),
  logout: () => invoke<void>("logout"),
  search: (query: string) => invoke<SearchResults>("search", { query }),
  /** Latest searches kept, most recent first (gitea#211). */
  searchHistory: () => invoke<string[]>("search_history"),
  /** Keeps a query in the history (gitea#248: `search` no longer does it). */
  noteSearchHistory: (query: string) => invoke<string[]>("note_search_history", { query }),
  removeSearchHistory: (query: string) => invoke<string[]>("remove_search_history", { query }),
  clearSearchHistory: () => invoke<string[]>("clear_search_history"),
  /** Local listening history (gitea#202): recent and most listened albums. */
  playHistory: () => invoke<PlayHistory>("play_history"),
  clearPlayHistory: () => invoke<void>("clear_play_history"),
  /** Content of an export's `listening-history.json` (#346, desktop): adds the missing plays. */
  importPlayHistory: (text: string) => invoke<HistoryImport>("import_play_history", { text }),
  playStats: (period: StatsPeriod) => invoke<PlayStats>("play_stats", { period }),
  recapPeriods: () => invoke<RecapPeriod[]>("recap_periods"),
  recap: (year: number, month: number | null) => invoke<Recap>("recap", { year, month }),
  smartList: (list: SmartList) => invoke<Track[]>("smart_list", { list }),
  customSmartLists: () => invoke<CustomSmartList[]>("custom_smart_lists"),
  customSmartList: (id: string) => invoke<CustomSmartList | null>("custom_smart_list", { id }),
  createCustomSmartList: (input: CustomSmartListInput) =>
    invoke<CustomSmartList>("create_custom_smart_list", { input }),
  updateCustomSmartList: (id: string, input: CustomSmartListInput) =>
    invoke<CustomSmartList>("update_custom_smart_list", { id, input }),
  deleteCustomSmartList: (id: string) => invoke<void>("delete_custom_smart_list", { id }),
  customSmartListTracks: (id: string) => invoke<Track[]>("custom_smart_list_tracks", { id }),
  smartListPresets: () => invoke<SmartPreset[]>("smart_list_presets"),
  /** Local Jam (gitea#25), desktop only: `null` if no Jam is running. */
  jamStatus: () => invoke<JamStatus | null>("jam_status"),
  jamOnlineAvailable: () => invoke<boolean>("jam_online_available"),
  /** Relay (gitea#452): the chosen address is checked (`/healthz`) before being saved. */
  listenbrainzStatus: () => invoke<ListenBrainzStatus>("listenbrainz_status"),
  listenbrainzConnect: (token: string) =>
    invoke<ListenBrainzStatus>("listenbrainz_connect", { token }),
  listenbrainzDisconnect: () => invoke<ListenBrainzStatus>("listenbrainz_disconnect"),
  lastfmAvailable: () => invoke<boolean>("lastfm_available"),
  lastfmStatus: () => invoke<LastFmStatus>("lastfm_status"),
  lastfmAuthStart: () => invoke<LastFmStatus>("lastfm_auth_start"),
  lastfmAuthFinish: () => invoke<LastFmStatus>("lastfm_auth_finish"),
  lastfmAuthCancel: () => invoke<LastFmStatus>("lastfm_auth_cancel"),
  lastfmDisconnect: () => invoke<LastFmStatus>("lastfm_disconnect"),
  relaySettings: () => invoke<RelayView>("relay_settings"),
  setRelaySettings: (change: RelayChange) => invoke<RelayView>("set_relay_settings", { change }),
  /** Compiled updates folder (gitea#452); `null`: no updates. */
  updateServer: () => invoke<string | null>("update_server"),
  /** Online, the address comes afterwards through `jam-status`. */
  startJam: (mode: JamMode) => invoke<JamStatus>("start_jam", { mode }),
  stopJam: () => invoke<void>("stop_jam"),
  /** Host rules, saved and applied (gitea#222, gitea#288); `null` without a Jam. */
  setJamRules: (rules: JamRules) => invoke<JamStatus | null>("set_jam_rules", { rules }),
  /** Suspends (`false`) or reopens the guests' additions (gitea#288). */
  setJamAddsOpen: (open: boolean) => invoke<JamStatus | null>("set_jam_adds_open", { open }),
  /** Bans a guest (their pending tracks are removed) or readmits them (gitea#288). */
  setJamGuestBanned: (id: number, banned: boolean) =>
    invoke<JamStatus | null>("set_jam_guest_banned", { id, banned }),
  /** Remote control (gitea#336): `null` if it is off. */
  remoteStatus: () => invoke<RemoteStatus | null>("remote_status"),
  /** Turns the remote control on (choice and code kept). */
  startRemote: () => invoke<RemoteStatus | null>("start_remote"),
  stopRemote: () => invoke<RemoteStatus | null>("stop_remote"),
  /** gitea#414: "Accept transfers"; `null` if the server stops. */
  setHandoffAccepted: (enabled: boolean) =>
    invoke<RemoteStatus | null>("set_handoff_accepted", { enabled }),
  /** gitea#414, phone: linked computer (never the code). */
  linkedComputer: () => invoke<LinkedComputer | null>("linked_computer"),
  /** #202, phone: last successfully linked computer address, to pre-fill the Address field. */
  lastComputerHost: () => invoke<string | null>("last_computer_host"),
  /** Address of the PC's remote control with its code after `#`, checked before being kept. */
  linkComputer: (link: string) => invoke<LinkedComputer>("link_computer", { link }),
  /** #202, Android: address and code received from `seaglass://link?host=…&code=…`, taken once. */
  takeComputerLinkPrefill: () => invoke<LinkPrefill | null>("take_computer_link_prefill"),
  /** #115, #178, Android: scans the PC remote's QR code, then links like `linkComputer`. */
  scanComputerLink: () => invoke<ScanComputerResult>("scan_computer_link"),
  /** #178, Android: cancels an in-flight scanner module download when leaving Settings. */
  cancelQrScan: () => invoke<void>("cancel_qr_scan"),
  unlinkComputer: () => invoke<void>("unlink_computer"),
  /** "Resume here": playback of the PC moves to the phone, the PC pauses. */
  handoffPull: () => invoke<void>("handoff_pull"),
  /** "Continue on the computer": the phone pauses, the PC resumes. */
  handoffPush: () => invoke<void>("handoff_push"),
  /** #176: active playback target and mirrored PC state. */
  remoteControlState: () => invoke<RemoteControlSnapshot>("remote_control_state"),
  setPlaybackTarget: (target: PlaybackTarget) =>
    invoke<RemoteControlSnapshot>("set_playback_target", { target }),
  setRemoteVisible: (visible: boolean) => invoke<void>("set_remote_visible", { visible }),
  remoteControlAction: (action: RemoteAction) => invoke<void>("remote_control_action", { action }),
  /** gitea#430: listening history exchanged with the linked computer; date of the last
   *  successful sync, `null` without a linked computer. Without `force`, nothing if recent. */
  syncHistory: (force: boolean) => invoke<number | null>("sync_history", { force }),
  /** New code: paired phones are disconnected. */
  renewRemoteCode: () => invoke<RemoteStatus | null>("renew_remote_code"),
  /** #62: "Link a phone", new relay key and 10 minutes for a phone to learn the route. */
  openHandoffPairing: () => invoke<RemoteStatus | null>("open_handoff_pairing"),
  album: (id: number) => invoke<AlbumPage>("album", { id }),
  artist: (id: number) => invoke<ArtistPage>("artist", { id }),
  /** Other versions and other albums by the artist (gitea#350), displayed album excluded. */
  albumRelated: (id: number) => invoke<AlbumRelated>("album_related", { id }),
  /** Large versions of a cover on screen (#494); `null` for an image that is not TIDAL's. */
  coverSizes: (url: string) => invoke<CoverSizes | null>("cover_sizes", { url }),
  /** Biography, similar artists, "Appears on" (gitea#205): each part can be empty. */
  artistExtra: (id: number) => invoke<ArtistExtra>("artist_extra", { id }),
  /** `null` if the playlist has not changed since `revision` (gitea#152). */
  playlist: (uuid: string, revision: string | null = null) =>
    invoke<PlaylistPage | null>("playlist", { uuid, revision }),
  /** Copy kept by the backend, without network: displayed while waiting for `playlist`. */
  cachedPlaylist: (uuid: string) => invoke<PlaylistPage | null>("cached_playlist", { uuid }),
  /** Copy of the tab saved at the last launch (gitea#181), without network; no mixes. */
  cachedLibrary: (tab: "tracks" | "albums" | "artists" | "playlists") =>
    invoke<LibraryList<unknown> | null>("cached_library", { tab }),
  /** Sizes of the copies kept on disk, `null` for a tab without a copy (#328). */
  libraryCounts: () => invoke<LibraryCounts>("library_counts"),
  mix: (id: string) => invoke<MixPage>("mix", { id }),
  radio: (seed: RadioSeed, id: number) => invoke<RadioPage>("radio", { seed, id }),
  libraryMixes: () => invoke<MixSummary[]>("library_mixes"),
  /** `null` if the liked tracks have not changed since `revision` (#309). */
  libraryTracks: (revision: string | null = null) =>
    invoke<LibraryList<TrackEntry> | null>("library_tracks", { revision }),
  libraryAlbums: () => invoke<LibraryList<AlbumSummary>>("library_albums"),
  libraryArtists: () => invoke<LibraryList<ArtistSummary>>("library_artists"),
  libraryPlaylists: () => invoke<LibraryList<PlaylistSummary>>("library_playlists"),
  home: () => invoke<HomeFeed>("home"),
  /** The home of the last launch, `null` without a stored session or without a copy (#310). */
  cachedHome: () => invoke<HomeSection[] | null>("cached_home"),
  /** The whole home, following pages included: replaces the first page. Still `more` if one of the
   *  pages failed. */
  homeRest: () => invoke<HomeFeed>("home_rest"),
  /** Completed feed of releases by followed artists (gitea#415); also emits `feed-unseen`. */
  feed: () => invoke<FeedItem[]>("feed"),
  /** Marks the whole last feed read as seen (page opening). */
  markFeedSeen: () => invoke<void>("mark_feed_seen"),
  /** `null` if TIDAL has no lyrics for this track. */
  lyrics: (trackId: TrackId) => invoke<Lyrics | null>("lyrics", { trackId }),
  /** Actual format, ReplayGain, BPM…: a read request, to only ask for on demand. */
  trackInfo: (trackId: TrackId) => invoke<TrackInfo>("track_info", { trackId }),
  /** TIDAL link contained in a pasted text, or `null` (a track resolves to its album). */
  openLink: (text: string) => invoke<LinkTarget | null>("open_link", { text }),
  /** Reads a playlist from another service and looks for its tracks (gitea#328); progress through
   *  `onImportProgress`. Nothing is saved. */
  importPlaylist: (link: string) => invoke<ImportPreview>("import_playlist", { link }),
  /** Stops the import in progress (page left). */
  cancelImport: () => invoke<void>("cancel_import"),
  /** Credits of the whole album, on demand (one request per page of 100 tracks). */
  albumCredits: (albumId: number) => invoke<AlbumCreditGroup[]>("album_credits", { albumId }),
  /** Batch of tracks of a contributor (gitea#429): `offset` = previous `nextOffset`, 0 at the start. */
  contributor: (artistId: number, offset: number) =>
    invoke<ContributorPage>("contributor", { artistId, offset }),
  /** Hi-res album with the same title, for an album that is not (gitea#59). */
  hiresTwinAlbum: (albumId: number) => invoke<AlbumSummary | null>("hires_twin_album", { albumId }),
  /** Identifiers of all favorites (updated afterwards by the `likes` event). */
  likes: () => invoke<LikedIds>("likes"),
  /** Adds to or removes from favorites; the `likes` event follows the confirmation. */
  setLiked: (target: LikeTarget, liked: boolean) => invoke<void>("set_liked", { target, liked }),
  /** Several tracks added to or removed from favorites at once (selection, gitea#332). */
  setTracksLiked: (trackIds: TrackId[], liked: boolean) =>
    invoke<void>("set_tracks_liked", { trackIds, liked }),
  /** Blocked tracks and artists (gitea#334), read from the service. */
  blocked: () => invoke<Blocked>("blocked"),
  /** Blocks or unblocks a track or an artist. */
  setBlocked: (target: BlockTarget, blocked: boolean) =>
    invoke<void>("set_blocked", { target, blocked }),
  /** Identifiers of "Save for later" (gitea#196), updated afterwards by the `later` event. */
  laterIds: () => invoke<LikedIds>("later_ids"),
  /** The whole "Save for later" list, from newest to oldest. */
  saveForLater: () => invoke<LibraryList<LaterItem>>("save_for_later"),
  /** Adds to or removes from "Save for later" (no mix); the `later` event follows. */
  setSavedForLater: (target: LikeTarget, saved: boolean) =>
    invoke<void>("set_saved_for_later", { target, saved }),
  /** Playlists created by the user, the only editable ones. */
  ownPlaylists: () => invoke<PlaylistSummary[]>("own_playlists"),
  /** Adds at the end, without duplicates; returns the number of tracks actually added. */
  addToPlaylist: (uuid: string, trackIds: TrackId[]) =>
    invoke<number>("add_to_playlist", { uuid, trackIds }),
  /** Creates a playlist with these tracks; returns its uuid. */
  createPlaylist: (title: string, trackIds: TrackId[]) =>
    invoke<string>("create_playlist", { title, trackIds }),
  /** `index`: position in the playlist (0 = first); refused if another track is there. */
  removeFromPlaylist: (uuid: string, index: number, trackId: TrackId) =>
    invoke<void>("remove_from_playlist", { uuid, index, trackId }),
  /** Removes several positions (gitea#332); everything is refused if one has changed. A failure
   *  halfway comes in the result, with what was removed (#402). */
  removeManyFromPlaylist: (uuid: string, items: PlaylistItem[]) =>
    invoke<ListOpsResult>("remove_many_from_playlist", { uuid, items }),
  /** Puts a removed track back at its position (undo, gitea#349); `false` if nothing was added. */
  restoreToPlaylist: (uuid: string, index: number, trackId: TrackId) =>
    invoke<boolean>("restore_to_playlist", { uuid, index, trackId }),
  /** Moves the track from `from` to `to` (final position, 0 = first, gitea#201). */
  moveInPlaylist: (uuid: string, from: number, to: number, trackId: TrackId) =>
    invoke<void>("move_in_playlist", { uuid, from, to, trackId }),
  /** Renames and changes the description (gitea#201). */
  editPlaylist: (uuid: string, title: string, description: string) =>
    invoke<void>("edit_playlist", { uuid, title, description }),
  deletePlaylist: (uuid: string) => invoke<void>("delete_playlist", { uuid }),
  /** Playlist folders (gitea#331), sorted by name; empty if the user has none. */
  playlistFolders: () => invoke<PlaylistFolder[]>("playlist_folders"),
  /** Creates a folder at the root, with these playlists inside. */
  createFolder: (name: string, uuids: string[]) =>
    invoke<PlaylistFolder>("create_folder", { name, uuids }),
  renameFolder: (id: string, name: string) => invoke<void>("rename_folder", { id, name }),
  /** Puts playlists in a folder, or moves them back to the root (`folderId` null). */
  moveToFolder: (uuids: string[], folderId: string | null) =>
    invoke<void>("move_to_folder", { uuids, folderId }),
  /** Deletes a folder; its playlists are kept, at the root. */
  deleteFolder: (id: string) => invoke<void>("delete_folder", { id }),
  /** Duplicates and unavailable tracks of one of your playlists (gitea#382). */
  playlistCleanup: (uuid: string) => invoke<CleanupReport>("playlist_cleanup", { uuid }),
  /** Applies the chosen changes (positions of the report, in any order). */
  cleanPlaylist: (uuid: string, ops: ListOp[]) =>
    invoke<ListOpsResult>("clean_playlist", { uuid, ops }),
  /** Undoes: `plan` = the `undo` of the cleanup or of the removal of several tracks, or the `rest`
   *  of an undo stopped by an error. */
  undoPlaylistCleanup: (uuid: string, plan: ListPlan) =>
    invoke<ListOpsResult>("undo_playlist_cleanup", { uuid, plan }),
  /** Duplicates and unavailable tracks among the liked tracks (gitea#382). */
  likedCleanup: () => invoke<CleanupReport>("liked_cleanup"),
  /** Applies changes to the liked tracks, or undoes them; the `likes` event follows. */
  cleanLiked: (ops: ListOp[]) => invoke<ListOpsResult>("clean_liked", { ops }),
  /** Blind test (gitea#434): game of `rounds` rounds drawn from `trackIds`. */
  /** With `jam`, the guests of the current Jam play too (gitea#441). */
  blindTestStart: (
    trackIds: TrackId[],
    mode: BlindMode,
    rounds: number,
    title: string,
    jam = false,
    hostPlays = true,
  ) => invoke<void>("blind_test_start", { trackIds, mode, rounds, title, jam, hostPlays }),
  /** Reveals the round without waiting for the missing answers (with several players). */
  blindTestReveal: () => invoke<void>("blind_test_reveal"),
  blindTestAnswer: (answer: BlindAnswer) => invoke<void>("blind_test_answer", { answer }),
  blindTestReplay: () => invoke<void>("blind_test_replay"),
  blindTestNext: () => invoke<void>("blind_test_next"),
  blindTestQuit: () => invoke<void>("blind_test_quit"),
  blindTestState: () => invoke<BlindTestView | null>("blind_test_state"),
  /** `shuffle`: `true` turns shuffle on and starts on a random track, `false` turns it off
   *  ("Play" buttons, gitea#526), `null` keeps the current mode (a track picked in a list). */
  playTracks: (
    trackIds: TrackId[],
    startIndex: number,
    shuffle: boolean | null = null,
    source: PlaySource | null = null,
  ) => {
    expectTrackChange();
    return invoke<void>("play_tracks", { trackIds, startIndex, shuffle, source });
  },
  /** Android: true once after the `seaglass://drive` link or the app shortcut (gitea#193). */
  takeDriveRequest: () => invoke<boolean>("take_drive_request"),
  /** Android: pin requested by an icon shortcut or the `seaglass://pin/…` link
   *  (gitea#335), only once. */
  takePinRequest: () => invoke<Pin | null>("take_pin_request"),
  /** Android: screen kept on (driving mode, gitea#193); nothing on desktop. */
  keepScreenOn: (on: boolean) => invoke<void>("keep_screen_on", { on }),
  playNext: (trackId: TrackId) => invoke<void>("play_next", { trackId }),
  addToQueue: (trackId: TrackId) => invoke<void>("add_to_queue", { trackId }),
  /** Several tracks in order: at the head of the queue with `next` ("Play next"), else at the end. */
  enqueueTracks: (trackIds: TrackId[], next: boolean) =>
    invoke<void>("enqueue_tracks", { trackIds, next }),
  removeFromQueue: (index: number) => invoke<void>("remove_from_queue", { index }),
  /** Removes the pending suggestion (`QueueView.suggestedNext`, #379), if it is still this track. */
  removeSuggestion: (trackId: TrackId) => invoke<void>("remove_suggestion", { trackId }),
  /** Moves the entry `from` of the manual queue so that it ends at index `to`. */
  moveInQueue: (from: number, to: number) => invoke<void>("move_in_queue", { from, to }),
  clearQueue: () => invoke<void>("clear_queue"),
  /** Undoes the last clearing or removal of a track from the queue (gitea#349); `false` if the
   *  queue has changed since. */
  restoreQueue: () => invoke<boolean>("restore_queue"),
  /** Plays the track `index` of `QueueView.manual` or `.upcoming` (gitea#167); no effect if it is no
   *  longer `trackId` (queue changed since the display). */
  playFromQueue: (part: QueuePart, index: number, trackId: TrackId) => {
    expectTrackChange();
    return invoke<void>("play_from_queue", { part, index, trackId });
  },
  /** Answer to the "Hi-res edition available" banner, valid for the whole album (gitea#59). */
  answerHiresOffer: (accept: boolean) => invoke<void>("answer_hires_offer", { accept }),
  /** Pause after a duration or at the end of the current track; `null` cancels (gitea#85). */
  setSleepTimer: (timer: SleepRequest | null) => invoke<void>("set_sleep_timer", { timer }),
  next: () => {
    expectTrackChange();
    return invoke<void>("next");
  },
  previous: () => {
    expectTrackChange();
    return invoke<void>("previous");
  },
  togglePause: () => invoke<void>("toggle_pause"),
  seek: (seconds: number) => invoke<void>("seek", { seconds }),
  setShuffle: (enabled: boolean) => invoke<void>("set_shuffle", { enabled }),
  /** Suggested tracks mixed into the list, shuffled or not (#438). */
  setSuggestions: (enabled: boolean) => invoke<void>("set_suggestions", { enabled }),
  setRepeat: (mode: Repeat) => invoke<void>("set_repeat", { mode }),
  /** 0 to 100; restores the sound if it was muted (except at 0). */
  setVolume: (volume: number) => invoke<void>("set_volume", { volume }),
  setMuted: (muted: boolean) => invoke<void>("set_muted", { muted }),
  playerState: () => invoke<PlayerState>("player_state"),
  queueState: () => invoke<QueueView>("queue_state"),
  queueTrackIds: () => invoke<number[]>("queue_track_ids"),
  uiSettings: () => invoke<UiSettings>("ui_settings"),
  setUiSettings: (settings: UiSettings) => invoke<void>("set_ui_settings", { settings }),
  globalShortcutsStatus: () => invoke<GlobalShortcutsStatus>("global_shortcuts_status"),
  /** Effective language (setting, or system language). */
  language: () => invoke<Lang>("language"),
  /** Saves the setting; returns the effective language. */
  setLanguage: (language: LanguagePref) => invoke<Lang>("set_language", { language }),
  /** Sections displayed, in screen order; returns the saved layout. */
  setHomeLayout: (sections: { key: string; hidden: boolean }[]) =>
    invoke<HomeLayout>("set_home_layout", { sections }),
  /** Shows or hides the "Featured" banner (gitea#185); returns the saved layout. */
  setHomeFeatured: (shown: boolean) => invoke<HomeLayout>("set_home_featured", { shown }),
  resetHomeLayout: () => invoke<HomeLayout>("reset_home_layout"),
  /** Opens the website, the repository or a new issue in the browser (gitea#188, gitea#517); fixed URLs on the Rust side. */
  openProjectPage: (page: ProjectPage) => invoke<void>("open_project_page", { page }),
  /** TIDAL Rewind in the browser (#129): the address stays in the backend. */
  openRewind: () => invoke<void>("open_rewind"),
  /** gitea#192: true only once if the previous launch crashed. */
  takeCrashNotice: () => invoke<boolean>("take_crash_notice"),
  /** Report of the last crash, to copy into an issue. */
  lastCrashReport: () => invoke<string | null>("last_crash_report"),
  /** End of the log of this launch. */
  currentLog: () => invoke<string | null>("current_log"),
  /** gitea#352: settings of this device as JSON, to paste elsewhere. */
  exportSettings: () => invoke<string>("export_settings"),
  /** Restores a pasted backup; keys `ui.theme`, `playback.autoRadio`… */
  importSettings: (text: string) => invoke<ImportReport>("import_settings", { text }),
  changelog: () => invoke<Release[]>("changelog"),
  /** Highlights of the last updates (#515), for this platform and in the current language. */
  whatsNew: () => invoke<WhatsNew>("whats_new"),
  /** They were shown: nothing unseen until the next update. */
  markWhatsNewSeen: () => invoke<void>("mark_whats_new_seen"),
  /** Desktop: log folder in the explorer. */
  openLogDir: () => invoke<void>("open_log_dir"),
  /** Desktop (gitea#330): exports the library as JSON and CSV in Documents\Seaglass. */
  exportLibrary: () => invoke<LibraryExportReport>("export_library"),
  cancelLibraryExport: () => invoke<void>("cancel_library_export"),
  /** Replaces the pins; returns the saved list (validated, without duplicates). */
  setPins: (pins: Pin[]) => invoke<Pin[]>("set_pins", { pins }),
  /** Remembers the sort of a list (`null`: forgets it); returns the saved sorts. */
  setListSort: (list: string, sort: TrackSort | null) =>
    invoke<ListSort[]>("set_list_sort", { list, sort }),
  playbackSettings: () => invoke<PlaybackSettings>("playback_settings"),
  /** Saves and applies live (without reloading the current track). */
  setPlaybackSettings: (settings: PlaybackSettings) =>
    invoke<void>("set_playback_settings", { settings }),
  /** Android (gitea#492): battery cap of the moment; `null` if the battery changes nothing. */
  qualityCap: () => invoke<QualityCap | null>("quality_cap"),
  /** gitea#428: parses an AutoEQ "ParametricEQ.txt"; profile with identifier 0, no name. */
  parseAutoeq: (text: string) => invoke<EqProfile>("parse_autoeq", { text }),
  /** #364: gains of a profile's filters while a slider moves, heard and not saved. */
  previewEqGains: (profile: number, gains: number[]) =>
    invoke<void>("preview_eq_gains", { profile, gains }),
  /** Output devices known to mpv; the rest arrives through `audio-devices`. */
  audioDevices: () => invoke<AudioDevices>("audio_devices"),
  /** Platform of the app: chooses the layout (touch on Android). */
  platform: () => invoke<Platform>("platform"),
  /** Actual launch-at-startup state, read from the system. */
  autostartEnabled: () => invoke<boolean>("autostart_enabled"),
  /** True if Discord presence can be offered (desktop, Discord app compiled, gitea#215). */
  discordAvailable: () => invoke<boolean>("discord_available"),
  /** Desktop only: Discord accounts seen on this computer (#498); the changes arrive through
   * `discord-accounts`. */
  discordAccounts: () => invoke<DiscordAccount[]>("discord_accounts"),
  /** Shows the presence on an account, or stops; the new list arrives through the event. */
  setDiscordAccount: (id: string, on: boolean) => invoke<void>("set_discord_account", { id, on }),
  /** Outputs that exclusive mode can be offered for (gitea#245, gitea#17, #371). */
  exclusiveSupport: () => invoke<ExclusiveSupport>("exclusive_support"),
  /** Returns the state read again after the change. */
  setAutostart: (enabled: boolean) => invoke<boolean>("set_autostart", { enabled }),
  /** Desktop only: full screen of the main window (gitea#131). */
  /** Android: true once after a tap on the notification (gitea#163). */
  takeNowPlayingRequest: () => invoke<boolean>("take_now_playing_request"),
  /** Android: link received through the "Share" menu (gitea#203), only once. */
  takeSharedLink: () => invoke<LinkTarget | null>("take_shared_link"),
  /** Android 12+: `https://tidal.com/…` links given to the app; `null` = nothing to set (gitea#203). */
  linkHandling: () => invoke<{ enabled: boolean } | null>("link_handling"),
  /** Android: opens the app's "Open by default" setting. */
  openLinkSettings: () => invoke<void>("open_link_settings"),
  fullscreen: () => invoke<boolean>("fullscreen"),
  /** Returns the state read again; the rest also arrives through `fullscreen`. */
  setFullscreen: (fullscreen: boolean) => invoke<boolean>("set_fullscreen", { fullscreen }),
  /** Desktop mini player (gitea#384): opening it hides the main window, closing it shows it again. */
  openMiniPlayer: () => invoke<void>("open_mini_player"),
  closeMiniPlayer: () => invoke<void>("close_mini_player"),
  miniPlayerOnTop: () => invoke<boolean>("mini_player_on_top"),
  /** Returns the kept state. */
  setMiniPlayerOnTop: (onTop: boolean) => invoke<boolean>("set_mini_player_on_top", { onTop }),
  /** Side of the controls on which the lyrics are open (#477), `null` while closed. */
  miniPlayerLyrics: () => invoke<LyricsSide | null>("mini_player_lyrics"),
  /** The side comes back through `mini-player-lyrics`. */
  setMiniPlayerLyrics: (open: boolean) => invoke<void>("set_mini_player_lyrics", { open }),
  updateStatus: () => invoke<UpdateInfo | null>("update_status"),
  /** False on Linux outside an AppImage (gitea#314) and on macOS (#371): updates to do by hand. */
  updatesAvailable: () => invoke<boolean>("updates_available"),
  /** The installer closes the app then relaunches it (Linux: AppImage replaced, then relaunch). */
  installUpdate: () => invoke<void>("install_update"),
  /** Checks right away: the update ready (re-emitted as `update-ready`), being
   *  downloaded (`downloading`, `update-ready` will follow), or `null` if up to date. */
  checkForUpdates: () => invoke<UpdateInfo | null>("check_for_updates"),
};

export const events = {
  /** gitea#430: listens received from the other device (count): reload the displayed history. */
  onHistorySynced: (cb: (added: number) => void): Promise<UnlistenFn> =>
    listen<number>("history-synced", (e) => cb(e.payload)),
  /** #176: active playback target and mirrored PC state. */
  onRemoteControlState: (cb: (state: RemoteControlSnapshot) => void): Promise<UnlistenFn> =>
    listen<RemoteControlSnapshot>("remote-control-state", (e) => cb(e.payload)),
  /** #192: PC volume stepped by Android hardware volume keys while controlling the computer. */
  onRemoteVolumeStep: (cb: (level: number) => void): Promise<UnlistenFn> =>
    listen<number>("remote-volume-step", (e) => cb(e.payload)),
  /** Jam (gitea#25): connection to the relay (connected, reconnection, new address). */
  onJamStatus: (cb: (status: JamStatus) => void): Promise<UnlistenFn> =>
    listen<JamStatus>("jam-status", (e) => cb(e.payload)),
  /** Jam (gitea#25): a guest added or removed tracks, or was banned (gitea#288). */
  onJamGuests: (cb: (update: JamGuestsUpdate) => void): Promise<UnlistenFn> =>
    listen<JamGuestsUpdate>("jam-guests", (e) => cb(e.payload)),
  onPlayerState: (cb: (s: PlayerState) => void): Promise<UnlistenFn> =>
    listen<PlayerState>("player-state", (e) => cb(e.payload)),
  onBlindTest: (cb: (view: BlindTestView | null) => void): Promise<UnlistenFn> =>
    listen<BlindTestView | null>("blind-test", (e) => cb(e.payload)),
  onQueueState: (cb: (q: QueueView) => void): Promise<UnlistenFn> =>
    listen<QueueView>("queue-state", (e) => cb(e.payload)),
  onUpdateReady: (cb: (u: UpdateInfo) => void): Promise<UnlistenFn> =>
    listen<UpdateInfo>("update-ready", (e) => cb(e.payload)),
  /** Android: the system's own verification refused the update (#367). */
  onUpdateRefused: (cb: (reason: UpdateRefusal) => void): Promise<UnlistenFn> =>
    listen<UpdateRefusal>("update-refused", (e) => cb(e.payload)),
  /** Desktop: the installer download failed (error message, gitea#187). */
  onUpdateFailed: (cb: (message: string) => void): Promise<UnlistenFn> =>
    listen<string>("update-failed", (e) => cb(e.payload)),
  /** gitea#330: progress of the library export. */
  /** Playlist import (gitea#328): tracks searched on TIDAL. */
  onImportProgress: (cb: (p: ImportProgress) => void): Promise<UnlistenFn> =>
    listen<ImportProgress>("import-progress", (e) => cb(e.payload)),
  onLibraryExport: (cb: (p: LibraryExportProgress) => void): Promise<UnlistenFn> =>
    listen<LibraryExportProgress>("library-export", (e) => cb(e.payload)),
  onLikes: (cb: (ids: LikedIds) => void): Promise<UnlistenFn> =>
    listen<LikedIds>("likes", (e) => cb(e.payload)),
  onLater: (cb: (ids: LikedIds) => void): Promise<UnlistenFn> =>
    listen<LikedIds>("later", (e) => cb(e.payload)),
  onAudioDevices: (cb: (d: AudioDevices) => void): Promise<UnlistenFn> =>
    listen<AudioDevices>("audio-devices", (e) => cb(e.payload)),
  /** Playback settings changed by the backend (profile of an output device, gitea#416):
   *  to read again. */
  onPlaybackSettings: (cb: () => void): Promise<UnlistenFn> =>
    listen<null>("playback-settings", () => cb()),
  /** Android: tap on the notification (gitea#163); the request is taken with `takeNowPlayingRequest`. */
  onOpenNowPlaying: (cb: () => void): Promise<UnlistenFn> =>
    listen<null>("open-now-playing", () => cb()),
  /** Android: driving mode requested (gitea#193); the request is taken with `takeDriveRequest`. */
  onOpenDrive: (cb: () => void): Promise<UnlistenFn> => listen<null>("open-drive", () => cb()),
  /** Android: pin to read (gitea#335); it is taken with `takePinRequest`. */
  onOpenPin: (cb: () => void): Promise<UnlistenFn> => listen<null>("open-pin", () => cb()),
  /** Shared link ready (Android, gitea#203) or notification tapped (gitea#435); it is taken with
   * `takeSharedLink`. */
  onSharedLink: (cb: () => void): Promise<UnlistenFn> => listen<null>("open-link", () => cb()),
  /** #202, Android: `seaglass://link` received from the web remote; taken with
   * `takeComputerLinkPrefill`. */
  onOpenLinkComputer: (cb: () => void): Promise<UnlistenFn> =>
    listen<null>("open-link-computer", () => cb()),
  /** Global shortcut run by the UI (gitea#413): "Like" only. */
  onGlobalShortcut: (cb: (action: GlobalAction) => void): Promise<UnlistenFn> =>
    listen<GlobalAction>("global-shortcut", (e) => cb(e.payload)),
  onDiscordAccounts: (cb: (accounts: DiscordAccount[]) => void): Promise<UnlistenFn> =>
    listen<DiscordAccount[]>("discord-accounts", (e) => cb(e.payload)),
  /** Item of the macOS menu bar that the page runs (#371). */
  onMenuAction: (cb: (action: MenuAction) => void): Promise<UnlistenFn> =>
    listen<MenuAction>("menu-action", (e) => cb(e.payload)),
  onFullscreen: (cb: (fullscreen: boolean) => void): Promise<UnlistenFn> =>
    listen<boolean>("fullscreen", (e) => cb(e.payload)),
  /** Lyrics of the mini player opened or closed (#477), just before the window changes size. */
  onMiniPlayerLyrics: (cb: (side: LyricsSide | null) => void): Promise<UnlistenFn> =>
    listen<LyricsSide | null>("mini-player-lyrics", (e) => cb(e.payload)),
  /** TIDAL refused the refresh midway: sign-in needed again (gitea#259). */
  onSessionLost: (cb: () => void): Promise<UnlistenFn> => listen<null>("session-lost", () => cb()),
  /** Number of unseen news from the feed (gitea#415). */
  onFeedUnseen: (cb: (count: number) => void): Promise<UnlistenFn> =>
    listen<number>("feed-unseen", (e) => cb(e.payload)),
  onToast: (cb: (t: Toast) => void): Promise<UnlistenFn> =>
    listen<Toast>("toast", (e) => cb(e.payload)),
  /** #178, Android: Play services is downloading the QR scanner module (`percent: null` = unknown %). */
  onQrScannerDownload: (cb: (state: QrScannerDownload) => void): Promise<UnlistenFn> =>
    listen<QrScannerDownload>("qr-scanner-download", (e) => cb(e.payload)),
};
