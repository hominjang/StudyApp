import { useEffect, useRef } from 'react';
import type { ReactNode } from 'react';

/** Native modal supplies focus trapping and a backdrop; cancellation follows the caller's guard. */
export function ModalDialog({ label, busy = false, onDismiss, children }: {
  label: string; busy?: boolean; onDismiss: () => void; children: ReactNode;
}) {
  const ref=useRef<HTMLDialogElement>(null);
  useEffect(()=>{const node=ref.current;if(node&&!node.open)node.showModal();return()=>{if(node?.open)node.close();};},[]);
  return <dialog ref={ref} className="app-dialog" aria-label={label} onCancel={e=>{e.preventDefault();if(!busy)onDismiss();}}>{children}</dialog>;
}
