import { useState, type DragEvent } from 'react'
import type { OutlineItem } from '../DraftEditor'

type Props = {
  items: OutlineItem[]
  onSelect: (item: OutlineItem) => void
  onMove: (sourceId: string, targetId: string, position: 'before' | 'after') => void
}

export function OutlinePane({ items, onSelect, onMove }: Props) {
  const [draggedOutlineId, setDraggedOutlineId] = useState<string | null>(null)
  const [outlineDropTarget, setOutlineDropTarget] = useState<{
    id: string
    position: 'before' | 'after'
  } | null>(null)

  function canDropOutlineItem(targetId: string): boolean {
    if (!draggedOutlineId || draggedOutlineId === targetId) return false
    const draggedIndex = items.findIndex((item) => item.id === draggedOutlineId)
    if (draggedIndex === -1) return false
    const draggedLevel = items[draggedIndex].level
    for (let index = draggedIndex + 1; index < items.length; index += 1) {
      if (items[index].level <= draggedLevel) break
      if (items[index].id === targetId) return false
    }
    return true
  }

  function outlineDropPosition(event: DragEvent<HTMLLIElement>): 'before' | 'after' {
    const rect = event.currentTarget.getBoundingClientRect()
    return event.clientY < rect.top + rect.height / 2 ? 'before' : 'after'
  }

  function handleOutlineDrop(item: OutlineItem, event: DragEvent<HTMLLIElement>) {
    event.preventDefault()
    const sourceId = draggedOutlineId ?? event.dataTransfer.getData('text/plain')
    const position = outlineDropPosition(event)
    setDraggedOutlineId(null)
    setOutlineDropTarget(null)
    if (!sourceId || sourceId === item.id) return
    if (!canDropOutlineItem(item.id)) return
    onMove(sourceId, item.id, position)
  }

  return (
    <section aria-labelledby="outline-heading">
      <h2 id="outline-heading" className="section-heading">
        Outline
      </h2>
      {items.length === 0 ? (
        <p className="muted small">No headings yet. Add headings in the draft to see them here.</p>
      ) : (
        <nav aria-label="Document outline">
          <ul className="document-outline">
            {items.map((item) => {
              const isDragging = draggedOutlineId === item.id
              const dropPosition =
                outlineDropTarget?.id === item.id ? outlineDropTarget.position : null
              return (
                <li
                  key={item.id}
                  className={`outline-item outline-level-${item.level} ${
                    isDragging ? 'dragging' : ''
                  } ${dropPosition ? `drop-${dropPosition}` : ''}`}
                  draggable
                  onDragStart={(event) => {
                    setDraggedOutlineId(item.id)
                    setOutlineDropTarget(null)
                    event.dataTransfer.effectAllowed = 'move'
                    event.dataTransfer.setData('text/plain', item.id)
                  }}
                  onDragEnd={() => {
                    setDraggedOutlineId(null)
                    setOutlineDropTarget(null)
                  }}
                  onDragOver={(event) => {
                    if (!canDropOutlineItem(item.id)) return
                    event.preventDefault()
                    event.dataTransfer.dropEffect = 'move'
                    const position = outlineDropPosition(event)
                    setOutlineDropTarget((current) =>
                      current?.id === item.id && current.position === position
                        ? current
                        : { id: item.id, position },
                    )
                  }}
                  onDragLeave={(event) => {
                    if (
                      event.relatedTarget instanceof Node &&
                      event.currentTarget.contains(event.relatedTarget)
                    ) {
                      return
                    }
                    setOutlineDropTarget((current) => (current?.id === item.id ? null : current))
                  }}
                  onDrop={(event) => handleOutlineDrop(item, event)}
                >
                  <span className="outline-drag-handle" aria-hidden="true" title="Drag to reorder">
                    ⠿
                  </span>
                  <button
                    type="button"
                    className="outline-link"
                    onClick={() => onSelect(item)}
                    title={`Go to ${item.text}`}
                  >
                    {item.text}
                  </button>
                </li>
              )
            })}
          </ul>
        </nav>
      )}
    </section>
  )
}
