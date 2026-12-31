import type { Preview } from '@storybook/react-vite'
import '../src/tokens.css'

const preview: Preview = {
  parameters: {
    backgrounds: {
      default: 'bloody-dark',
      values: [{ name: 'bloody-dark', value: '#0A0A0A' }],
    },
  },
}

export default preview
