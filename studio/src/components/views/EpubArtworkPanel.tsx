import type { ArtworkInventory } from '../../core/epubArtwork';

export function EpubArtworkPanel({ inventory, copy }: { inventory: ArtworkInventory; copy: (zh: string, en: string) => string }) {
  const { cover, images, placements, image_count, placement_count, omissions } = inventory;
  return <details open style={{ margin: '10px 0' }}>
    <summary>{copy('\u539f\u4e66\u63d2\u56fe\u6e05\u5355', 'Source artwork inventory')}</summary>
    <p>{copy(`\u652f\u6301\u7684\u56fe\u7247\uff1a${image_count}\uff1b\u56fe\u7247\u4f4d\u7f6e\uff1a${placement_count}\u3002`, `Supported images: ${image_count}; placements: ${placement_count}.`)}</p>
    <p>{cover ? <>{copy('\u539f\u4e66\u5c01\u9762\uff1a', 'Declared source cover: ')}<code>{cover}</code></>
      : copy('\u672a\u627e\u5230\u652f\u6301\u7684\u58f0\u660e\u5c01\u9762\u3002', 'No supported declared cover was found.')}</p>
    <p>{copy('\u4ec5\u4f9b\u6838\u5bf9\u3002\u4e0d\u663e\u793a\u3001\u590d\u5236\u6216\u5e94\u7528\u56fe\u7247\u3002', 'For review only. No artwork was displayed, copied, or applied.')}</p>
    {images.length > 0 && <ul aria-label={copy('\u56fe\u7247', 'Images')}>
      {images.map(image => <li key={image.name}><code>{image.name}</code> ({image.media_type}, {image.size_bytes} B)</li>)}
    </ul>}
    {images.length < image_count && <p>{copy(`\u663e\u793a ${images.length} / ${image_count} \u5f20\u56fe\u7247\u3002`, `Showing ${images.length} of ${image_count} images.`)}</p>}
    {placements.length > 0 && <ul aria-label={copy('\u539f\u4e66\u56fe\u7247\u4f4d\u7f6e', 'Source image placements')}>
      {placements.map(item => <li key={`${item.spine_position}:${item.body_image_position}`}>
        {copy(`\u539f\u4e66\u9605\u8bfb\u987a\u5e8f\u7b2c ${item.spine_position} \u4e2a\u6587\u6863\uff0c\u6b63\u6587\u7b2c ${item.body_image_position} \u5f20\u56fe\uff1a`, `Source spine document ${item.spine_position}, body image ${item.body_image_position}: `)}
        <code>{item.name}</code>{item.alt && <> ({item.alt})</>}
        {item.source_caption && <div>{copy('\u539f\u4e66\u56fe\u6ce8\uff08\u672a\u6838\u5b9e\uff0c\u4e0d\u4ee3\u8868\u6388\u6743\uff09\uff1a', 'Source caption (unverified; not permission): ')}{item.source_caption}</div>}
      </li>)}
    </ul>}
    {placements.length < placement_count && <p>{copy(`\u663e\u793a ${placements.length} / ${placement_count} \u4e2a\u4f4d\u7f6e\u3002`, `Showing ${placements.length} of ${placement_count} placements.`)}</p>}
    {Object.keys(omissions).length > 0 && <p>{copy('\u8df3\u8fc7\u539f\u56e0\u53ca\u6b21\u6570\uff1a', 'Omission reasons and counts: ')}
      {Object.entries(omissions).map(([reason, count]) => `${reason.replaceAll('_', ' ')} (${count})`).join(', ')}
    </p>}
  </details>;
}
