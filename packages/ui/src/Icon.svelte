<!-- Lucide icons under the names of what they mean here. Only these get into the bundle. -->
<script module lang="ts">
  import ArrowLeft from '@lucide/svelte/icons/arrow-left'
  import Bold from '@lucide/svelte/icons/bold'
  import Bug from '@lucide/svelte/icons/bug'
  import Star from '@lucide/svelte/icons/star'
  import Bot from '@lucide/svelte/icons/bot'
  import Box from '@lucide/svelte/icons/box'
  import Check from '@lucide/svelte/icons/check'
  import ChevronDown from '@lucide/svelte/icons/chevron-down'
  import ChevronRight from '@lucide/svelte/icons/chevron-right'
  import Code from '@lucide/svelte/icons/code'
  import Copy from '@lucide/svelte/icons/copy'
  import Download from '@lucide/svelte/icons/download'
  import Ellipsis from '@lucide/svelte/icons/ellipsis'
  import ExternalLink from '@lucide/svelte/icons/external-link'
  import FilePlus from '@lucide/svelte/icons/file-plus'
  import FileSymlink from '@lucide/svelte/icons/file-symlink'
  import FileText from '@lucide/svelte/icons/file-text'
  import Folder from '@lucide/svelte/icons/folder'
  import FolderInput from '@lucide/svelte/icons/folder-input'
  import FolderOpen from '@lucide/svelte/icons/folder-open'
  import FolderPlus from '@lucide/svelte/icons/folder-plus'
  import Folders from '@lucide/svelte/icons/folders'
  import Heading1 from '@lucide/svelte/icons/heading-1'
  import Heading2 from '@lucide/svelte/icons/heading-2'
  import Heading3 from '@lucide/svelte/icons/heading-3'
  import History from '@lucide/svelte/icons/history'
  import House from '@lucide/svelte/icons/house'
  import Image from '@lucide/svelte/icons/image'
  import ImageUp from '@lucide/svelte/icons/image-up'
  import Info from '@lucide/svelte/icons/info'
  import Italic from '@lucide/svelte/icons/italic'
  import Keyboard from '@lucide/svelte/icons/keyboard'
  import Link from '@lucide/svelte/icons/link'
  import List from '@lucide/svelte/icons/list'
  import ListOrdered from '@lucide/svelte/icons/list-ordered'
  import ListTodo from '@lucide/svelte/icons/list-todo'
  import Lock from '@lucide/svelte/icons/lock'
  import LogOut from '@lucide/svelte/icons/log-out'
  import Menu from '@lucide/svelte/icons/menu'
  import Minus from '@lucide/svelte/icons/minus'
  import Monitor from '@lucide/svelte/icons/monitor'
  import Moon from '@lucide/svelte/icons/moon'
  import Palette from '@lucide/svelte/icons/palette'
  import PanelLeft from '@lucide/svelte/icons/panel-left'
  import Waypoints from '@lucide/svelte/icons/waypoints'
  import Maximize from '@lucide/svelte/icons/maximize'
  import Pencil from '@lucide/svelte/icons/pencil'
  import Pilcrow from '@lucide/svelte/icons/pilcrow'
  import Plus from '@lucide/svelte/icons/plus'
  import Scale from '@lucide/svelte/icons/scale'
  import Search from '@lucide/svelte/icons/search'
  import Settings from '@lucide/svelte/icons/settings'
  import Share2 from '@lucide/svelte/icons/share-2'
  import SlidersHorizontal from '@lucide/svelte/icons/sliders-horizontal'
  import SquareCode from '@lucide/svelte/icons/square-code'
  import Strikethrough from '@lucide/svelte/icons/strikethrough'
  import Sun from '@lucide/svelte/icons/sun'
  import Table from '@lucide/svelte/icons/table'
  import TextQuote from '@lucide/svelte/icons/text-quote'
  import Hash from '@lucide/svelte/icons/hash'
  import Trash2 from '@lucide/svelte/icons/trash-2'
  import Type from '@lucide/svelte/icons/type'
  import Undo2 from '@lucide/svelte/icons/undo-2'
  import Upload from '@lucide/svelte/icons/upload'
  import Users from '@lucide/svelte/icons/users'
  import ChevronsUpDown from '@lucide/svelte/icons/chevrons-up-down'
  import X from '@lucide/svelte/icons/x'

  const icons = {
    check: Check,
    down: ChevronDown,
    choose: ChevronsUpDown,
    right: ChevronRight,
    plus: Plus,
    search: Search,
    clock: History,
    pencil: Pencil,
    more: Ellipsis,
    folder: Folder,
    folderOpen: FolderOpen,
    folderPlus: FolderPlus,
    folderMove: FolderInput,
    folders: Folders,
    page: FileText,
    pagePlus: FilePlus,
    pageLink: FileSymlink,
    lock: Lock,
    back: ArrowLeft,
    home: House,
    menu: Menu,
    sidebar: PanelLeft,
    close: X,
    trash: Trash2,
    link: Link,
    share: Share2,
    people: Users,
    settings: Settings,
    sliders: SlidersHorizontal,
    palette: Palette,
    keyboard: Keyboard,
    info: Info,
    legal: Scale,
    type: Type,
    signOut: LogOut,
    sun: Sun,
    moon: Moon,
    monitor: Monitor,
    copy: Copy,
    download: Download,
    upload: Upload,
    graph: Waypoints,
    tag: Hash,
    star: Star,
    bug: Bug,
    fit: Maximize,
    external: ExternalLink,
    ai: Bot,
    restore: Undo2,
    project: Box,
    bold: Bold,
    italic: Italic,
    strike: Strikethrough,
    code: Code,
    text: Pilcrow,
    heading1: Heading1,
    heading2: Heading2,
    heading3: Heading3,
    bullets: List,
    numbers: ListOrdered,
    tasks: ListTodo,
    quote: TextQuote,
    codeBlock: SquareCode,
    table: Table,
    divider: Minus,
    image: Image,
    imageReplace: ImageUp,
  }
  export type IconName = keyof typeof icons
</script>

<script lang="ts">
  let { name }: { name: IconName } = $props()
  const Glyph = $derived(icons[name])
</script>

<Glyph class="size-4 flex-none" strokeWidth={1.6} aria-hidden="true" />
