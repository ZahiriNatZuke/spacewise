/**
 * La marca trabajando: las tres barras del logo cambian de largo, cada una a su ritmo. Es el único
 * cargador de la app (0.4.2). No dice nada a un lector de pantalla: el texto lo pone quien lo usa.
 */
export function Loader({ size = 'sm' }: { size?: 'sm' | 'lg' }) {
  return (
    <span className="loader" data-size={size} aria-hidden="true">
      <i />
      <i />
      <i />
    </span>
  );
}
