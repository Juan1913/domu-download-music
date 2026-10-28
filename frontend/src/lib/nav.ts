import DownloadSimple from 'phosphor-svelte/lib/DownloadSimpleIcon'
import Gear from 'phosphor-svelte/lib/GearIcon'
import LinkSimple from 'phosphor-svelte/lib/LinkSimpleIcon'
import MagnifyingGlass from 'phosphor-svelte/lib/MagnifyingGlassIcon'
import Question from 'phosphor-svelte/lib/QuestionIcon'
import Tag from 'phosphor-svelte/lib/TagIcon'
import type { View } from './types'

export interface NavItem {
  id: View
  label: string
  short: string
  icon: typeof MagnifyingGlass
}

/** Main destinations, shared by the sidebar and the mobile tab bar. */
export const mainNav: NavItem[] = [
  { id: 'search', label: 'Buscar', short: 'Buscar', icon: MagnifyingGlass },
  { id: 'genres', label: 'Géneros', short: 'Géneros', icon: Tag },
  { id: 'downloads', label: 'Descargas', short: 'Descargas', icon: DownloadSimple },
  { id: 'check', label: 'Comprobar enlace', short: 'Enlace', icon: LinkSimple },
]

export const secondaryNav: NavItem[] = [
  { id: 'settings', label: 'Ajustes', short: 'Ajustes', icon: Gear },
  { id: 'help', label: 'Cómo funciona', short: 'Ayuda', icon: Question },
]
