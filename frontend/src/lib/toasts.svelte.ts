export type ToastKind = 'info' | 'success' | 'error'

export interface Toast {
  id: number
  kind: ToastKind
  message: string
  action?: { label: string; run: () => void }
}

/** Transient notifications; errors stay a little longer than confirmations. */
class Toasts {
  items = $state<Toast[]>([])
  #next = 1

  push(kind: ToastKind, message: string, action?: Toast['action']) {
    const id = this.#next++
    this.items = [...this.items.slice(-3), { id, kind, message, action }]
    setTimeout(() => this.dismiss(id), kind === 'error' ? 8000 : 5000)
  }

  dismiss(id: number) {
    this.items = this.items.filter((t) => t.id !== id)
  }
}

export const toasts = new Toasts()
