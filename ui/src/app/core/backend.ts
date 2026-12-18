import { Injectable } from '@angular/core';
import { convertFileSrc, invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import type { ChatEvent } from './chat';
import { getCurrentWebview } from '@tauri-apps/api/webview';

import {
  BatchOutcome,
  ConfirmRequest,
  EditIntent,
  EditOutcome,
  ExportOptions,
  Filmstrip,
  Finish,
  Hints,
  Job,
  JournalEntry,
  McpInfo,
  MixReport,
  ReviewReport,
  SkillProposal,
  Bench,
  UpdateInfo,
  Rewording,
  SavedStyle,
  SceneChange,
  SceneMade,
  SceneOrder,
  Shorts,
  Sound,
  MediaItem,
  ProjectState,
  Speech,
  Startup,
  TemplateInfo,
  TextStyle,
} from './models';
import type { Lang } from './i18n';

export interface Events {
  'project-changed': ProjectState;
  'job-updated': Job;
  'mcp-log': JournalEntry;
  'confirm-request': ConfirmRequest;
  'confirm-closed': string;
  'mcp-activity': null;
  'mcp-info': McpInfo;
  'update-progress': number;
  'chat-event': ChatEvent;
}

export type FileDrop = { type: 'over' } | { type: 'leave' } | { type: 'drop'; paths: string[] };

/** Seul point de contact avec le backend Rust. */
@Injectable({ providedIn: 'root' })
export class Backend {
  on<K extends keyof Events>(event: K, handler: (payload: Events[K]) => void): Promise<unknown> {
    return listen<Events[K]>(event, (e) => handler(e.payload));
  }

  onFileDrop(handler: (drop: FileDrop) => void): Promise<unknown> {
    return getCurrentWebview().onDragDropEvent(({ payload }) => {
      if (payload.type === 'drop') handler({ type: 'drop', paths: payload.paths });
      else handler({ type: payload.type === 'leave' ? 'leave' : 'over' });
    });
  }

  /** URL lisible par `<video>` / `<img>` d'un fichier du projet. */
  fileUrl(dir: string, relative: string): string {
    const separator = dir.includes('\\') ? '\\' : '/';
    return convertFileSrc(`${dir}${separator}${relative.replace(/[\\/]/g, separator)}`);
  }

  getState = () => invoke<Startup>('get_state');
  edit = (intent: EditIntent) => invoke<EditOutcome>('edit', { intent });
  editBatch = (actions: EditIntent[], label: string) =>
    invoke<BatchOutcome>('edit_batch', { actions, label });
  undo = () => invoke<string>('undo');
  redo = () => invoke<string>('redo');
  undoMcp = () => invoke<{ undone: number; remaining: number }>('undo_mcp');
  importMedia = (path: string) => invoke<MediaItem>('import_media', { path });
  addMedia = (name: string, bytes: Uint8Array) =>
    invoke<MediaItem>('add_media', bytes, { headers: { name } });
  addRecording = (bytes: Uint8Array) => invoke<MediaItem>('add_recording', bytes);
  deleteMedia = (id: string) => invoke<EditOutcome>('delete_media', { id });
  analyzeMix = () => invoke<MixReport>('analyze_mix');
  reviewEdit = () => invoke<ReviewReport>('review_edit');
  setFinish = (finish: Finish | null) => invoke<number>('set_finish', { finish });
  skillProposals = () => invoke<SkillProposal[]>('skill_proposals');
  measureSkillProposal = (id: number) => invoke<Bench>('measure_skill_proposal', { id });
  acceptSkillProposal = (id: number, bench: string) =>
    invoke<SkillProposal>('accept_skill_proposal', { id, bench });
  refuseSkillProposal = (id: number, reason: string) =>
    invoke<SkillProposal>('refuse_skill_proposal', { id, reason });
  exportSkills = () => invoke<string>('export_skills');
  openBench = () => invoke<void>('open_bench');
  generateSound = (sound: Sound) => invoke<MediaItem>('generate_sound', { sound });
  createScene = (name: string, order: SceneOrder) =>
    invoke<SceneMade>('create_scene', { name, order });
  updateScene = (clipId: string, change: SceneChange) =>
    invoke<SceneMade>('update_scene', { clipId, change });
  sceneReel = (order: SceneOrder) => invoke<ArrayBuffer>('scene_reel', { order });
  sceneThemes = () => invoke<string[]>('scene_themes');
  listShorts = () => invoke<Shorts>('list_shorts');
  openShort = (folder: string) => invoke<void>('open_short', { folder });
  openParent = () => invoke<void>('open_parent');
  chatSend = (text: string) => invoke<void>('chat_send', { text });
  chatStop = () => invoke<void>('chat_stop');
  chatReset = () => invoke<void>('chat_reset');
  pickMedia = () => invoke<string[]>('pick_media');
  pickProject = () => invoke<boolean>('pick_project');
  openPublishSite = (site: 'youtube' | 'tiktok') => invoke<void>('open_publish_site', { site });
  checkUpdate = () => invoke<UpdateInfo | null>('check_update');
  installUpdate = () => invoke<void>('install_update');
  listTemplates = (lang: Lang) => invoke<TemplateInfo[]>('list_templates', { lang });
  saveTemplate = (name: string) => invoke<TemplateInfo>('save_template', { name });
  removeTemplate = (id: string) => invoke<void>('remove_template', { id });
  newFromTemplate = (id: string, lang: Lang) => invoke<boolean>('new_from_template', { id, lang });
  saveProject = () => invoke<void>('save_project');
  speech = () => invoke<Speech>('speech');
  transcribeTimeline = (hints: Hints, again: boolean) =>
    invoke<void>('transcribe_timeline', { hints, again });
  reword = (wanted: Rewording) =>
    invoke<{ passages: number; captions: number }>('reword', { wanted });
  captionTimeline = (hints: Hints) => invoke<number>('caption_timeline', { hints });
  redoCaptions = (start: number, end: number) => invoke<number>('redo_captions', { start, end });
  captionStyles = () => invoke<SavedStyle[]>('caption_styles');
  saveCaptionStyle = (name: string, style: TextStyle) =>
    invoke<SavedStyle>('save_caption_style', { name, style });
  removeCaptionStyle = (name: string) => invoke<void>('remove_caption_style', { name });
  restyleCaptions = (style: TextStyle) => invoke<number>('restyle_captions', { style });
  clearCaptions = () => invoke<{ y: number; clear: boolean }>('clear_captions');
  cleanTimeline = () => invoke<number>('clean_timeline');
  cutSilences = () => invoke<number>('cut_silences');
  export = (options: ExportOptions, name: string | null) =>
    invoke<Job>('export', { options, name });
  listJobs = () => invoke<Job[]>('list_jobs');
  cancelJob = (id: string) => invoke<void>('cancel_job', { id });
  reveal = (id: string) => invoke<void>('reveal', { id });
  openFolder = () => invoke<void>('open_folder');
  waveform = (id: string) => invoke<ArrayBuffer>('waveform', { id });
  filmstrip = (id: string) => invoke<Filmstrip>('filmstrip', { id });
  mcpJournal = () => invoke<JournalEntry[]>('mcp_journal');
  mcpInfo = () => invoke<McpInfo>('mcp_info');
  setMcpPort = (port: number) => invoke<McpInfo>('set_mcp_port', { port });
  regenerateMcpToken = () => invoke<McpInfo>('regenerate_mcp_token');
  setAutoAccept = (enabled: boolean) => invoke<McpInfo>('set_auto_accept', { enabled });
  resolveConfirmation = (id: string, accepted: boolean) =>
    invoke<void>('resolve_confirmation', { id, accepted });
}
